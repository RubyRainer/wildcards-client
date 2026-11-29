//! The lobby bridge: Lua functions the Wild Cards addon and login screens use to talk to the
//! launcher's local agent (host your world, join a friend's), and to switch the client between
//! your own world and a friend's.
//!
//! Lua API (every interface VM):
//! - `WC_Lobby_Call(method, path, body)` -> `answer` or `nil, error`: a blocking call to the agent.
//! - `WC_Lobby_Start(method, path, body)` -> `id`; `WC_Lobby_Take(id)` -> `waiting, answer, error`:
//!   the same call on a background thread, polled from `OnUpdate` so the game never freezes.
//! - `WC_Lobby_SetGate(address, token, user, password)`: route the next login through a friend's
//!   gate with the account their launcher issued; `WC_Lobby_SetGate(nil)` goes back home.
//! - `WC_Lobby_GetGate()` -> `address, user, password` while joined.
//! - `WC_Lobby_HomeLogin()` -> `user, password` of your own world (from the launcher).
//! - `WC_Lobby_RequestSwitch()`: the next character screen disconnects and logs in again
//!   (through the gate when one is set, else home); `WC_Lobby_TakeSwitch()` reads and clears it.
//!
//! The agent listens on 127.0.0.1 (`WC_AGENT_PORT`, default 3727) and answers only calls that
//! carry the secret the launcher started the client with (`WC_AGENT_SECRET`), so a web page
//! cannot drive it.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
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

/// The account the launcher issued for the friend's world we joined.
static JOINED_LOGIN: Mutex<Option<(String, String)>> = Mutex::new(None);
/// This PC's own world account, as the launcher started the client.
static HOME_LOGIN: Mutex<Option<(String, String)>> = Mutex::new(None);
/// The next character screen should disconnect and log in again.
static SWITCH_PENDING: AtomicBool = AtomicBool::new(false);

type BackgroundCall = (Instant, Option<Result<String, String>>);
static BACKGROUND_CALLS: Mutex<Option<HashMap<u32, BackgroundCall>>> = Mutex::new(None);
static NEXT_CALL_ID: Mutex<u32> = Mutex::new(0);

/// Keep the home login the launcher passed in (`WOW_USER`, `WOW_PASS`), so leaving a friend's
/// world can log back in to our own.
pub fn remember_home_login() {
    if let (Ok(user), Ok(password)) = (std::env::var("WOW_USER"), std::env::var("WOW_PASS")) {
        if !user.is_empty() {
            *HOME_LOGIN.lock().unwrap_or_else(PoisonError::into_inner) = Some((user, password));
        }
    }
}

/// Installs the `WC_Lobby_*` functions in a VM.
pub fn register(lua: &Lua) -> LuaResult<()> {
    let globals = lua.globals();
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
    globals.set(
        "WC_Lobby_HomeLogin",
        lua.create_function(|_, ()| {
            let home = HOME_LOGIN.lock().unwrap_or_else(PoisonError::into_inner).clone();
            Ok(match home {
                Some((user, password)) => (Some(user), Some(password)),
                None => (None, None),
            })
        })?,
    )?;
    globals.set(
        "WC_Lobby_RequestSwitch",
        lua.create_function(|_, ()| {
            // The login that follows the disconnect: the friend's world through the gate when
            // one is set, else home.
            let login = if current_gate().is_some() {
                JOINED_LOGIN.lock().unwrap_or_else(PoisonError::into_inner).clone()
            } else {
                HOME_LOGIN.lock().unwrap_or_else(PoisonError::into_inner).clone()
            };
            if let Some((user, password)) = login {
                benilla_app::queue_login(user, password);
            }
            SWITCH_PENDING.store(true, Ordering::SeqCst);
            Ok(())
        })?,
    )?;
    globals.set(
        "WC_Lobby_TakeSwitch",
        lua.create_function(|_, ()| Ok(SWITCH_PENDING.swap(false, Ordering::SeqCst)))?,
    )?;
    Ok(())
}

/// The login screens' half of a switch, run in every VM (it does nothing outside the login
/// screens): a character screen with a switch pending disconnects. The login that follows was
/// queued by `WC_Lobby_RequestSwitch` and goes out by itself (`benilla_app::queue_login`).
pub const GLUE_HOOKS: &str = r#"
if CharacterSelect_OnShow and not WC_LobbyGlueHooked then
    WC_LobbyGlueHooked = true
    local frame = CreateFrame("Frame", "WildCardsLobbyGlue")
    frame:SetScript("OnUpdate", function()
        if this.disconnectIn then
            this.disconnectIn = this.disconnectIn - arg1
            if this.disconnectIn <= 0 then
                this.disconnectIn = nil
                DisconnectFromServer()
            end
        end
    end)
    local function AtCharacterSelect()
        if WC_Lobby_TakeSwitch() then
            frame.disconnectIn = 0.2
        end
    end
    local originalCharacterSelect = CharacterSelect_OnShow
    function CharacterSelect_OnShow()
        originalCharacterSelect()
        AtCharacterSelect()
    end
    -- The screen may already be up when this VM was seeded.
    if CharacterSelect and CharacterSelect:IsVisible() then
        AtCharacterSelect()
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
