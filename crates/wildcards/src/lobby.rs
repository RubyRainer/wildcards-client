//! The server bridge: Lua functions the login screen uses to talk to the launcher's local agent,
//! which lets the game in to the Wild Cards server (`WC_SERVER`, like play.example.com) through
//! the server's tunnel.
//!
//! Lua API (every interface VM):
//! - `WC_Lobby_Server()` -> the server's address, or `nil` (no launcher: log in directly).
//! - `WC_Lobby_Call(method, path, body)` -> `answer` or `nil, error`: a blocking call to the agent.
//! - `WC_Lobby_Start(method, path, body)` -> `id`; `WC_Lobby_Take(id)` -> `waiting, answer, error`:
//!   the same call on a background thread, polled from `OnUpdate` so the game never freezes.
//! - `WC_Lobby_SetGate(address, token, user, password)`: route the next login through the
//!   agent's tunnel with the pass the server issued; `WC_Lobby_SetGate(nil)` logs in directly.
//! - `WC_Lobby_GetGate()` -> `address, user, password` while one is set.
//!
//! The login screen stays the game's own (`GLUE_HOOKS`): its Login button asks the agent to let
//! the account in first, then logs in through the tunnel.
//!
//! The agent listens on 127.0.0.1 (`WC_AGENT_PORT`, default 3727) and answers only calls that
//! carry the secret the launcher started the client with (`WC_AGENT_SECRET`), so a web page
//! cannot drive it.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use benilla_mlua::{Lua, Result as LuaResult};
use benilla_protocol::{current_gate, set_gate, Gate};

const DEFAULT_AGENT_PORT: u16 = 3727;
const CONNECT_TIMEOUT: Duration = Duration::from_millis(300);
/// Joining waits for the host's gate across the internet, so allow it longer than a local answer.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(20);
const ANSWER_LIMIT: u64 = 256 * 1024;
const UNCOLLECTED_CALL_LIFETIME: Duration = Duration::from_secs(120);

/// The account the current gate pass was issued for.
static JOINED_LOGIN: Mutex<Option<(String, String)>> = Mutex::new(None);

type BackgroundCall = (Instant, Option<Result<String, String>>);
static BACKGROUND_CALLS: Mutex<Option<HashMap<u32, BackgroundCall>>> = Mutex::new(None);
static NEXT_CALL_ID: Mutex<u32> = Mutex::new(0);

/// The server the launcher plays on (`WC_SERVER`), if it started the client.
fn server() -> Option<String> {
    std::env::var("WC_SERVER")
        .ok()
        .map(|server| server.trim().to_string())
        .filter(|server| !server.is_empty())
}

/// Installs the `WC_Lobby_*` functions in a VM.
pub fn register(lua: &Lua) -> LuaResult<()> {
    let globals = lua.globals();
    globals.set("WC_Lobby_Server", lua.create_function(|_, ()| Ok(server()))?)?;
    globals.set(
        "WC_Lobby_Call",
        lua.create_function(|_, (method, path, body): (String, String, Option<String>)| {
            Ok(match call_agent(&method, &path, body.as_deref().unwrap_or("")) {
                Ok(answer) => (Some(answer), None),
                Err(error) => (None, Some(error)),
            })
        })?,
    )?;
    globals.set(
        "WC_Lobby_Start",
        lua.create_function(|_, (method, path, body): (String, String, Option<String>)| {
            Ok(start_background_call(method, path, body.unwrap_or_default()))
        })?,
    )?;
    globals.set(
        "WC_Lobby_Take",
        lua.create_function(|_, id: u32| {
            Ok(match take_background_call(id) {
                None => (true, None, None),
                Some(Ok(answer)) => (false, Some(answer), None),
                Some(Err(error)) => (false, None, Some(error)),
            })
        })?,
    )?;
    globals.set(
        "WC_Lobby_SetGate",
        lua.create_function(
            |_, (address, token, user, password): (Option<String>, Option<String>, Option<String>, Option<String>)| {
                let joined = match (address, token, user, password) {
                    (Some(address), Some(token), Some(user), Some(password))
                        if !address.is_empty() && !token.is_empty() && !user.is_empty() =>
                    {
                        Some((Gate { address, token }, user, password))
                    }
                    _ => None,
                };
                set_gate(joined.as_ref().map(|(gate, _, _)| gate.clone()));
                *JOINED_LOGIN.lock().unwrap_or_else(PoisonError::into_inner) =
                    joined.map(|(_, user, password)| (user, password));
                Ok(())
            },
        )?,
    )?;
    globals.set(
        "WC_Lobby_GetGate",
        lua.create_function(|_, ()| {
            let login = JOINED_LOGIN.lock().unwrap_or_else(PoisonError::into_inner).clone();
            Ok(match (current_gate(), login) {
                (Some(gate), Some((user, password))) => (Some(gate.address), Some(user), Some(password)),
                _ => (None, None, None),
            })
        })?,
    )?;
    Ok(())
}

/// The login screen, run in every VM (it does nothing outside the login screens, or without a
/// server from the launcher). The screen is the game's own; its Login button
/// (`DefaultServerLogin`) first asks the agent to let the account in (`POST /join`: the server
/// checks the password and issues a pass, and the agent opens its tunnel), then logs in through
/// the tunnel. A refusal (wrong password, not let in yet, server down) shows in the game's own
/// dialog.
pub const GLUE_HOOKS: &str = r#"
if DefaultServerLogin and GlueDialog_Show and GlueDialogTypes and WC_Lobby_Server and not WC_LoginHooked then
    local server = WC_Lobby_Server()
    if server then
        WC_LoginHooked = true
        local login = DefaultServerLogin
        local pending

        local function Encode(text)
            local encoded = string.gsub(tostring(text or ""), "([^%w%-_%.])", function(c)
                return string.format("%%%02X", string.byte(c))
            end)
            return encoded
        end

        local function Fields(answer)
            local line = answer or ""
            local stop = string.find(line, "\n", 1, true)
            if stop then line = string.sub(line, 1, stop - 1) end
            local fields, start = {}, 1
            while true do
                local tab = string.find(line, "\t", start, true)
                if not tab then
                    table.insert(fields, string.sub(line, start))
                    return fields
                end
                table.insert(fields, string.sub(line, start, tab - 1))
                start = tab + 1
            end
        end

        GlueDialogTypes["WC_JOINING"] = {
            text = "",
            button1 = CANCEL,
            OnAccept = function() pending = nil end,
        }

        local frame = CreateFrame("Frame", "WildCardsLoginGlue")
        frame:SetScript("OnUpdate", function()
            if not pending then return end
            local waiting, answer, problem = WC_Lobby_Take(pending.id)
            if waiting then return end
            local account, password = pending.account, pending.password
            pending = nil
            local f = Fields(answer)
            if problem or f[1] ~= "joined" then
                GlueDialog_Show("OKAY", problem or ("Couldn't reach " .. server .. "."))
                return
            end
            GlueDialog:Hide()
            WC_Lobby_SetGate(f[2], f[3], f[4], f[5])
            login(account, password)
        end)

        function DefaultServerLogin(account, password)
            if pending then return end
            -- An empty box gets the game's own answer.
            if not account or account == "" or not password or password == "" then
                return login(account, password)
            end
            pending = {
                account = account,
                password = password,
                id = WC_Lobby_Start("POST", "/join", "code=" .. Encode(server) .. "&account=" .. Encode(account)
                    .. "&password=" .. Encode(password) .. "&name="),
            }
            GlueDialog_Show("WC_JOINING", LOGIN_STATE_CONNECTING or "Connecting...")
        end
    end
end
"#;

fn start_background_call(method: String, path: String, body: String) -> u32 {
    let id = {
        let mut next = NEXT_CALL_ID.lock().unwrap_or_else(PoisonError::into_inner);
        *next = next.wrapping_add(1);
        *next
    };
    {
        let mut guard = BACKGROUND_CALLS.lock().unwrap_or_else(PoisonError::into_inner);
        let calls = guard.get_or_insert_with(HashMap::new);
        calls.retain(|_, (started, _)| started.elapsed() < UNCOLLECTED_CALL_LIFETIME);
        calls.insert(id, (Instant::now(), None));
    }
    std::thread::spawn(move || {
        let answer = call_agent(&method, &path, &body);
        if let Some(calls) = BACKGROUND_CALLS.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
            if let Some((_, slot)) = calls.get_mut(&id) {
                *slot = Some(answer);
            }
        }
    });
    id
}

fn take_background_call(id: u32) -> Option<Result<String, String>> {
    let mut guard = BACKGROUND_CALLS.lock().unwrap_or_else(PoisonError::into_inner);
    let calls = guard.as_mut()?;
    match calls.get(&id) {
        Some((_, Some(_))) => calls.remove(&id).and_then(|(_, answer)| answer),
        Some((_, None)) => None,
        None => Some(Err("Unknown call.".to_string())),
    }
}

fn agent_port() -> u16 {
    std::env::var("WC_AGENT_PORT")
        .ok()
        .and_then(|port| port.parse().ok())
        .unwrap_or(DEFAULT_AGENT_PORT)
}

fn call_agent(method: &str, path: &str, body: &str) -> Result<String, String> {
    let address = SocketAddr::from(([127, 0, 0, 1], agent_port()));
    let mut stream = TcpStream::connect_timeout(&address, CONNECT_TIMEOUT)
        .map_err(|_| "The Wild Cards launcher isn't running.".to_string())?;
    stream
        .set_read_timeout(Some(ANSWER_TIMEOUT))
        .map_err(|e| e.to_string())?;
    let secret = std::env::var("WC_AGENT_SECRET").unwrap_or_default();
    let request = format!(
        "{method} {path} HTTP/1.0\r\nHost: 127.0.0.1\r\nX-WC-Secret: {secret}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    stream
        .write_all(request.as_bytes())
        .map_err(|e| e.to_string())?;
    let mut raw = Vec::new();
    stream
        .take(ANSWER_LIMIT)
        .read_to_end(&mut raw)
        .map_err(|_| "The Wild Cards launcher didn't answer.".to_string())?;
    let text = String::from_utf8_lossy(&raw);
    let (head, content) = text
        .split_once("\r\n\r\n")
        .ok_or_else(|| "The Wild Cards launcher sent a broken answer.".to_string())?;
    let ok = head
        .lines()
        .next()
        .is_some_and(|status| status.split_whitespace().nth(1) == Some("200"));
    if ok {
        Ok(content.to_string())
    } else {
        Err(content.trim().to_string())
    }
}
