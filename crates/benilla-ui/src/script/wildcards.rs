//! Wild Cards of Azeroth: what the quest helper (the Wild Cards addon's `WCQuests.lua`) needs from
//! the client that 1.12's own API doesn't give an addon: each quest log row's quest id (1.12 only
//! gives its title), the player's position in world yards and facing, a world point projected onto
//! the displayed world map, and the minimap's radius in yards. The addon carries where each quest
//! is done, in world yards, built from the server's world database. Also the spell on an action
//! slot, for `WCActionBar.lua` to swap a card's new rank in for the old one.

use mlua::{Lua, MultiValue, Value};

use super::action::ACTION_KIND_SPELL;
use super::binding_abi::number_arg;
use super::worldmap::UnitMapPositionQuery;
use super::Model;
use crate::widget::KindState;

fn coord(lua: &Lua, v: Value, usage: &'static str) -> mlua::Result<f32> {
    match lua.coerce_number(v)? {
        Some(n) => Ok(n as f32),
        None => Err(mlua::Error::RuntimeError(usage.into())),
    }
}

pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();

    // WC_GetQuestLogQuestID(index): the quest id of the quest log's row at `index` (as
    // GetQuestLogTitle counts them), nil on a header or past the end.
    g.set(
        "WC_GetQuestLogQuestID",
        lua.create_function(|lua, i: Value| {
            let n = number_arg(lua, i, "Usage: WC_GetQuestLogQuestID(index)")?;
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            let id = usize::try_from(n)
                .ok()
                .and_then(|n| model.quest_row(n))
                .filter(|row| !row.is_header && row.quest_id != 0)
                .map(|row| row.quest_id);
            Ok(id.map_or(Value::Nil, |id| Value::Number(f64::from(id))))
        })?,
    )?;

    // WC_GetPlayerWorldPosition(): map id, x, y of the player in world yards (x north, y west),
    // nothing without a player.
    g.set(
        "WC_GetPlayerWorldPosition",
        lua.create_function(|lua, ()| {
            let guid = {
                let model = lua.app_data_ref::<Model>().expect("model app_data");
                model.unit_guids.player
            };
            if guid == 0 {
                return Ok(MultiValue::new());
            }
            match super::live::ask(lua, &UnitMapPositionQuery(guid)).flatten() {
                Some(at) => Ok(MultiValue::from_vec(vec![
                    Value::Number(f64::from(at.map)),
                    Value::Number(f64::from(at.x)),
                    Value::Number(f64::from(at.y)),
                ])),
                None => Ok(MultiValue::new()),
            }
        })?,
    )?;

    // WC_GetPlayerFacing(): the player's facing in radians, 0 north, growing toward the west,
    // as the minimap's player arrow shows it.
    g.set(
        "WC_GetPlayerFacing",
        lua.create_function(|lua, ()| {
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            let facing = super::minimap::player_arrows(&model).into_iter().find_map(|h| {
                match model.arena.frame(h).map(|f| &f.kind_state) {
                    Some(KindState::Model(m)) => Some(m.facing),
                    _ => None,
                }
            });
            Ok(facing.map_or(Value::Nil, |f| Value::Number(f64::from(f))))
        })?,
    )?;

    // WC_WorldToMap(map, x, y): where the world point falls on the world map as it's shown now,
    // in the same 0-1 units as GetPlayerMapPosition (outside 0-1 when it's off the shown map);
    // nothing when the shown map can't hold it (another continent, an instance).
    g.set(
        "WC_WorldToMap",
        lua.create_function(|lua, (map, x, y): (Value, Value, Value)| {
            const USAGE: &str = "Usage: WC_WorldToMap(map, x, y)";
            let map = number_arg(lua, map, USAGE)?;
            let (x, y) = (coord(lua, x, USAGE)?, coord(lua, y, USAGE)?);
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            let wm = &model.worldmap;
            let selection = (wm.selection.0, wm.selection.1, wm.direct_area);
            let uv = u32::try_from(map).ok().and_then(|map| {
                let project = model.world_loc_projector.as_ref()?;
                project(selection, map, x, y)
            });
            Ok(match uv {
                Some((u, v)) => MultiValue::from_vec(vec![
                    Value::Number(f64::from(u)),
                    Value::Number(f64::from(v)),
                ]),
                None => MultiValue::new(),
            })
        })?,
    )?;

    // WC_GetActionSpell(slot): the spell id on action slot `slot` (1-120, as HasAction counts),
    // nil for an empty slot, an item or a macro. 1.12 only gives a slot's icon and tooltip; the
    // addon needs the id to put a card's new rank where the old rank is.
    g.set(
        "WC_GetActionSpell",
        lua.create_function(|lua, slot: Value| {
            let n = number_arg(lua, slot, "Usage: WC_GetActionSpell(slot)")?;
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            let id = u32::try_from(n)
                .ok()
                .and_then(|slot| model.actions.get(&slot))
                .filter(|a| a.kind & 0xf0 == ACTION_KIND_SPELL && a.action != 0)
                .map(|a| a.action);
            Ok(id.map_or(Value::Nil, |id| Value::Number(f64::from(id))))
        })?,
    )?;

    // WC_GetMinimapRadius(): how many yards the minimap shows from its centre to its edge at the
    // zoom it's at (indoors and outdoors differ).
    g.set(
        "WC_GetMinimapRadius",
        lua.create_function(|lua, ()| {
            let model = lua.app_data_ref::<Model>().expect("model app_data");
            Ok(f64::from(model.minimap.radius_yd()))
        })?,
    )?;

    Ok(())
}
