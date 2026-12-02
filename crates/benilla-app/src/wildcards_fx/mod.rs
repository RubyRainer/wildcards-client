//! Wild Cards: Classes. Brand-new effects for each class's new spells, drawn by the client itself
//! from glowing shapes, trails and particles (no spell effect models from the game's files): each
//! class has its own colours and look. `class_fx.tsv` (written by `tools/build-class-spells.py`)
//! names, for every spell id, the looks it plays and when:
//!
//! - `precast=` while it is cast, `cast=` at the caster when it goes off,
//! - `missile=` flies from the caster to each target, then `impact=` plays on it,
//! - `ground=` at the point it was cast at, `line=` ahead of the caster, `dash=` along a jump,
//!   `beam=` from the caster to the target, `burst=` where a trap's spell went off,
//! - `aura=` on every unit carrying the spell's aura, for as long as it lasts (and on the trap
//!   objects and creatures the spells place, from the table's `object` and `creature` rows).
//!
//! A look's `:` numbers are its size and length; `@2` swaps the class's two colours.
//!
//! The Wild Cards realm's card spells and their evolutions draw the same way, from `card_fx.tsv`
//! (kept by hand): each spell has its own two colours, and an evolution mixes the colours of the
//! two cards it fused and is drawn bigger (`size=`). The card spells were copied from stock
//! spells, so the stock effect models stay off for them ([`draws_own_look`]) while the stock
//! sounds and the caster's cast animation still play.

mod kit;
mod looks;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};

use bevy::prelude::*;
use benilla_protocol::EntityKind;

use crate::creature_anim::{CastEvent, CastEventKind, EmoteAnim, PlaySeq, SpellGoTargets};
use crate::net::{AuraFieldsChanged, NetEntity, ObjectStore};

use kit::{Anchor, Kit, MatCache, Painter, Part, Rng};

// ---------------------------------------------------------------------------
// The table
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Phase {
    Precast,
    Cast,
    Missile,
    Impact,
    Ground,
    Line,
    Dash,
    Beam,
    Aura,
    Burst,
    Summon,
}

#[derive(Clone, Debug)]
pub(super) struct Step {
    pub(super) phase: Phase,
    pub(super) name: String,
    pub(super) a: f32,
    pub(super) b: f32,
    pub(super) alt: bool,
    /// Its own colour (`@RRGGBB`), in place of the class's.
    pub(super) tint: Option<LinearRgba>,
}

/// One spell's (or trap's, or summon's) looks, in its class's colours.
#[derive(Debug)]
pub(super) struct SpellLook {
    pub(super) first: u32,
    pub(super) c1: LinearRgba,
    pub(super) c2: LinearRgba,
    pub(super) steps: Vec<Step>,
    /// How big it is drawn (`size=`, the card evolutions), 1 by default.
    pub(super) scale: f32,
    /// A card spell: its stock visual still plays the caster's cast animation, so this module
    /// doesn't play one of its own.
    pub(super) stock_anim: bool,
}

impl SpellLook {
    pub(super) fn colors(&self, alt: bool) -> (LinearRgba, LinearRgba) {
        if alt {
            (self.c2, self.c1)
        } else {
            (self.c1, self.c2)
        }
    }

    /// A step's colours: its own (`@RRGGBB`) or the class's.
    pub(super) fn step_colors(&self, step: &Step) -> (LinearRgba, LinearRgba) {
        match step.tint {
            Some(t) => (t, LinearRgba::new(t.red * 0.55, t.green * 0.55, t.blue * 0.55, t.alpha)),
            None => self.colors(step.alt),
        }
    }
    fn step(&self, phase: Phase) -> impl Iterator<Item = &Step> {
        self.steps.iter().filter(move |s| s.phase == phase)
    }
    fn has(&self, phase: Phase) -> bool {
        self.steps.iter().any(|s| s.phase == phase)
    }
}

#[derive(Resource, Default)]
pub(super) struct LookTable {
    spells: HashMap<u32, Arc<SpellLook>>,
    objects: HashMap<u32, Arc<SpellLook>>,
    creatures: HashMap<u32, Arc<SpellLook>>,
}

fn hex_color(text: &str) -> LinearRgba {
    let v = u32::from_str_radix(text.trim(), 16).unwrap_or(0xffffff);
    let srgb = Color::srgb_u8((v >> 16) as u8, (v >> 8) as u8, v as u8);
    srgb.to_linear()
}

fn parse_steps(recipe: &str) -> Vec<Step> {
    let mut steps = Vec::new();
    for part in recipe.split(';').map(str::trim).filter(|p| !p.is_empty()) {
        let Some((phase, rest)) = part.split_once('=') else { continue };
        let phase = match phase {
            "precast" => Phase::Precast,
            "cast" => Phase::Cast,
            "missile" => Phase::Missile,
            "impact" => Phase::Impact,
            "ground" => Phase::Ground,
            "line" => Phase::Line,
            "dash" => Phase::Dash,
            "beam" => Phase::Beam,
            "aura" | "trap" => Phase::Aura,
            "burst" => Phase::Burst,
            "summon" => Phase::Summon,
            _ => continue,
        };
        let (rest, alt, tint) = match rest.split_once('@') {
            Some((r, "2")) => (r, true, None),
            Some((r, hex)) if hex.len() == 6 => (r, false, Some(hex_color(hex))),
            Some((r, _)) => (r, false, None),
            None => (rest, false, None),
        };
        let mut fields = rest.split(':');
        let name = fields.next().unwrap_or_default().to_string();
        let a = fields.next().and_then(|x| x.parse().ok()).unwrap_or(0.0);
        let b = fields.next().and_then(|x| x.parse().ok()).unwrap_or(0.0);
        steps.push(Step { phase, name, a, b, alt, tint });
    }
    steps
}

/// A recipe's `size=` (how much bigger an evolution is drawn), 1 without one.
fn recipe_scale(recipe: &str) -> f32 {
    recipe
        .split(';')
        .filter_map(|p| p.trim().strip_prefix("size="))
        .find_map(|s| s.trim().parse::<f32>().ok())
        .filter(|s| *s > 0.0)
        .unwrap_or(1.0)
}

/// The Wild Cards realm's card spells, their evolutions and the creatures they summon.
const CARD_FX: &str = include_str!("card_fx.tsv");

fn load_table() -> LookTable {
    let mut table = LookTable::default();
    for (text, cards) in [(include_str!("class_fx.tsv"), false), (CARD_FX, true)] {
        for line in text.lines().skip(1) {
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() < 8 {
                continue;
            }
            let (Ok(first), Ok(last)) = (f[1].parse::<u32>(), f[2].parse::<u32>()) else { continue };
            let look = Arc::new(SpellLook {
                first,
                c1: hex_color(f[4]),
                c2: hex_color(f[5]),
                steps: parse_steps(f[7]),
                scale: recipe_scale(f[7]),
                stock_anim: cards,
            });
            let map = match f[0] {
                "object" => &mut table.objects,
                "creature" => &mut table.creatures,
                _ => &mut table.spells,
            };
            for id in first..=last {
                map.insert(id, look.clone());
            }
        }
    }
    table
}

/// Whether this module draws the spell's whole look: the card spells, whose stock effect models
/// (from the spell each was copied from) the spell effect code leaves out. Their stock sounds and
/// cast animations still play.
pub(crate) fn draws_own_look(spell_id: u32) -> bool {
    static IDS: OnceLock<HashSet<u32>> = OnceLock::new();
    IDS.get_or_init(|| {
        let mut ids = HashSet::new();
        for line in CARD_FX.lines().skip(1) {
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() >= 3 && f[0] == "spell" {
                if let (Ok(first), Ok(last)) = (f[1].parse::<u32>(), f[2].parse::<u32>()) {
                    ids.extend(first..=last);
                }
            }
        }
        ids
    })
    .contains(&spell_id)
}

// ---------------------------------------------------------------------------
// Messages and records
// ---------------------------------------------------------------------------

/// What a projectile or falling object brings where it lands.
#[derive(Clone)]
pub(super) enum Arrival {
    /// The spell's impacts, on the unit it flew to.
    Impact { look: Arc<SpellLook>, target: Option<Entity> },
    /// A named landing (a hammer, a comet, an arrow) at the point.
    Land { name: &'static str, c1: LinearRgba, c2: LinearRgba, radius: f32 },
}

#[derive(Message, Clone)]
pub(super) struct Arrived {
    pub(super) at: Vec3,
    pub(super) arrival: Arrival,
}

/// The aura looks on units, by (unit, spell's first rank).
#[derive(Resource, Default)]
struct AuraLooks(HashMap<(Entity, u32), Entity>);

/// Looks that end with a cast, by (caster, spell's first rank): a precast ends when the spell goes
/// off or fails, a channel's beam when the channel stops.
#[derive(Resource, Default)]
struct CastLooks(HashMap<(Entity, u32), CastParts>);

#[derive(Default)]
struct CastParts {
    precast: Vec<Entity>,
    channel: Vec<Entity>,
}

/// A unit that may be about to jump, teleport or charge: the dash look plays along its move.
#[derive(Component)]
struct DashWatch {
    unit: Entity,
    start: Vec3,
    name: String,
    look: Arc<SpellLook>,
    age: f32,
}

/// Where each unit was last frame (a teleport's start, when it lands in the same frame as the cast).
#[derive(Resource, Default)]
struct LastPositions(HashMap<Entity, Vec3>);

// ---------------------------------------------------------------------------
// Plugin
// ---------------------------------------------------------------------------

pub(crate) struct WildCardsFxPlugin;

impl Plugin for WildCardsFxPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(load_table())
            .init_resource::<MatCache>()
            .init_resource::<Rng>()
            .init_resource::<AuraLooks>()
            .init_resource::<CastLooks>()
            .init_resource::<LastPositions>()
            .add_message::<Arrived>()
            .add_systems(Startup, kit::build_kit)
            .add_systems(
                Update,
                (
                    (on_cast_events, on_spell_go, on_auras, on_objects, on_arrivals, watch_dashes, looks::rain, looks::timed),
                    (kit::fly, kit::emit, kit::follow, kit::orbit, kit::tick_parts),
                    (kit::lay_strips, kit::lay_links, kit::face_camera, remember_positions),
                )
                    .chain(),
            );
    }
}

/// Chest height on a unit, scaled with it.
fn chest(units: &Query<(&GlobalTransform, Option<&NetEntity>)>, unit: Entity) -> f32 {
    units.get(unit).ok().and_then(|(_, n)| n.map(|n| n.scale)).unwrap_or(1.0) * 1.2
}

/// The looks laid at the caster's own feet, wherever the spell aims.
fn at_feet(name: &str) -> bool {
    matches!(name, "rune_circle" | "dome" | "flower_field" | "quake")
}

/// The caster's arm swing or cast pose: the class spells have no stock visual to play one.
fn cast_anim(look: &SpellLook) -> u16 {
    let cast = |names: &[&str]| look.steps.iter().any(|s| s.phase == Phase::Cast && names.contains(&s.name.as_str()));
    if cast(&["arc"]) {
        17 // Attack1H
    } else if cast(&["ring", "shell", "howl", "bell"]) {
        55 // BattleRoar
    } else if look.steps.iter().any(|s| matches!(s.phase, Phase::Missile | Phase::Beam | Phase::Impact)
        || (s.phase == Phase::Ground && !at_feet(&s.name)))
    {
        53 // SpellCastDirected
    } else {
        54 // SpellCastOmni
    }
}

/// Cast starts end in precasts; a spell going off plays every look that needs only its caster
/// (it fires even when the spell hit nothing, where the target lists don't); a stop ends the
/// channel's beam.
#[allow(clippy::too_many_arguments)]
fn on_cast_events(
    mut commands: Commands,
    mut events: MessageReader<CastEvent>,
    table: Res<LookTable>,
    kit: Option<Res<Kit>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut cache: ResMut<MatCache>,
    mut rng: ResMut<Rng>,
    mut casts: ResMut<CastLooks>,
    units: Query<(&GlobalTransform, Option<&NetEntity>)>,
    last: Res<LastPositions>,
    mut anims: MessageWriter<EmoteAnim>,
    mut play_seq: ResMut<PlaySeq>,
) {
    let Some(kit) = kit else {
        events.clear();
        return;
    };
    for event in events.read() {
        let Some(look) = table.spells.get(&event.spell_id).cloned() else { continue };
        let look = &look;
        let key = (event.entity, look.first);
        match event.kind {
            CastEventKind::Start => {
                let mut painter = Painter { commands: &mut commands, kit: &kit, mats: &mut mats, cache: &mut cache, rng: &mut rng, scale: look.scale };
                for step in look.step(Phase::Precast) {
                    let (c1, c2) = look.step_colors(step);
                    let parts = looks::precast(&mut painter, &step.name, event.entity, c1, c2);
                    casts.0.entry(key).or_default().precast.extend(parts);
                }
            }
            CastEventKind::Go => {
                if let Some(parts) = casts.0.get_mut(&key) {
                    for part in parts.precast.drain(..) {
                        if let Ok(mut e) = commands.get_entity(part) {
                            e.despawn();
                        }
                    }
                }
                let Ok((global, _)) = units.get(event.entity) else {
                    debug!("wildcards_fx: {} went off from a unit with no transform", event.spell_id);
                    continue;
                };
                let caster = event.entity;
                let pos = global.translation();
                debug!("wildcards_fx: {} went off at {pos:?}", event.spell_id);
                let facing = ((global.rotation() * Vec3::NEG_Z) * Vec3::new(1.0, 0.0, 1.0)).normalize_or(Vec3::NEG_Z);
                if !look.stock_anim {
                    anims.write(EmoteAnim { entity: caster, anim_id: cast_anim(look), seq: play_seq.next(), via_player: false });
                }
                let mut painter = Painter { commands: &mut commands, kit: &kit, mats: &mut mats, cache: &mut cache, rng: &mut rng, scale: look.scale };
                for step in &look.steps {
                    let (c1, c2) = look.step_colors(step);
                    match step.phase {
                        // Wisps fly from what the spell hit: they play with the target lists.
                        Phase::Cast if step.name != "wisps_in" => {
                            looks::cast(&mut painter, &step.name, caster, pos, facing, c1, c2, step.a, &[]);
                        }
                        Phase::Line => looks::line(&mut painter, &step.name, pos, facing, step.a, c1, c2),
                        Phase::Dash => {
                            let start = last.0.get(&caster).copied().unwrap_or(pos);
                            painter.commands.spawn(DashWatch { unit: caster, start, name: step.name.clone(), look: look.clone(), age: 0.0 });
                            looks::dash_start(&mut painter, &step.name, start, c1, c2);
                        }
                        Phase::Summon => looks::summon_flash(&mut painter, &step.name, pos + facing * 2.0, c1, c2),
                        Phase::Ground if at_feet(&step.name) => {
                            looks::ground(&mut painter, &step.name, pos, Some(pos), step.a, step.b, c1, c2);
                        }
                        _ => {}
                    }
                }
            }
            CastEventKind::Fail | CastEventKind::Reap => {
                // A precast ends when the spell goes off or fails; a channel's beam when it stops.
                let channel_end = matches!(event.kind, CastEventKind::Fail | CastEventKind::Reap);
                if let Some(parts) = casts.0.get_mut(&key) {
                    let mut ended: Vec<Entity> = parts.precast.drain(..).collect();
                    if channel_end {
                        ended.extend(parts.channel.drain(..));
                    }
                    for part in ended {
                        if let Ok(mut e) = commands.get_entity(part) {
                            e.despawn();
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn on_spell_go(
    mut commands: Commands,
    mut gos: MessageReader<SpellGoTargets>,
    table: Res<LookTable>,
    kit: Option<Res<Kit>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut cache: ResMut<MatCache>,
    mut rng: ResMut<Rng>,
    units: Query<(&GlobalTransform, Option<&NetEntity>)>,
    mut casts: ResMut<CastLooks>,
) {
    let Some(kit) = kit else {
        gos.clear();
        return;
    };
    for go in gos.read() {
        let Some(look) = table.spells.get(&go.spell_id).cloned() else { continue };
        debug!("wildcards_fx: {} targets: {} hit, dest {:?}", go.spell_id, go.hits.len(), go.dest);
        let mut painter = Painter { commands: &mut commands, kit: &kit, mats: &mut mats, cache: &mut cache, rng: &mut rng, scale: look.scale };
        let caster = go.caster;
        let caster_pos = caster.and_then(|c| units.get(c).ok()).map(|(g, _)| g.translation());
        let caster_facing = caster
            .and_then(|c| units.get(c).ok())
            .map(|(g, _)| (g.rotation() * Vec3::NEG_Z) * Vec3::new(1.0, 0.0, 1.0))
            .map(|f| f.normalize_or(Vec3::NEG_Z))
            .unwrap_or(Vec3::NEG_Z);
        let hits: Vec<(Entity, Vec3)> = go
            .hits
            .iter()
            .filter_map(|&h| units.get(h).ok().map(|(g, _)| (h, g.translation())))
            .collect();
        let others: Vec<(Entity, Vec3)> = hits.iter().copied().filter(|(h, _)| Some(*h) != caster).collect();
        // A spell cast at a point plays there; one cast at a unit (a GM's `.cast`), at the unit.
        let ground = go.dest.or_else(|| others.first().map(|(_, p)| *p)).or(go.source).or(caster_pos);

        // The caster's own looks (flourishes, lines, dashes, areas at its feet) and its cast pose
        // play off the cast event ([`on_cast_events`]); these need the spell's targets.
        for step in &look.steps {
            let (c1, c2) = look.step_colors(step);
            match step.phase {
                Phase::Cast if step.name == "wisps_in" => {
                    if let (Some(caster), Some(pos)) = (caster, caster_pos) {
                        let targets: Vec<Vec3> = others.iter().map(|(_, p)| *p + Vec3::Y * 1.2).collect();
                        looks::cast(&mut painter, &step.name, caster, pos, caster_facing, c1, c2, step.a, &targets);
                    }
                }
                Phase::Missile => {
                    let Some(from) = caster_pos else { continue };
                    let from = from + Vec3::Y * 1.4 + caster_facing * 0.6;
                    if others.is_empty() {
                        if let Some(dest) = go.dest {
                            looks::missile(&mut painter, &step.name, from, Anchor::Point(dest), c1, c2, Arrival::Impact { look: look.clone(), target: None });
                        }
                    }
                    for (target, _) in &others {
                        let h = chest(&units, *target);
                        looks::missile(&mut painter, &step.name, from, Anchor::Unit(*target, h), c1, c2,
                            Arrival::Impact { look: look.clone(), target: Some(*target) });
                    }
                }
                Phase::Impact => {
                    if look.has(Phase::Missile) {
                        continue; // plays when the missile lands
                    }
                    let targets = if others.is_empty() { hits.clone() } else { others.clone() };
                    for (target, pos) in &targets {
                        looks::impact(&mut painter, &step.name, Some(*target), *pos, chest(&units, *target), c1, c2, caster_pos);
                    }
                }
                Phase::Ground if !at_feet(&step.name) => {
                    if let Some(at) = ground {
                        looks::ground(&mut painter, &step.name, at, caster_pos, step.a, step.b, c1, c2);
                    }
                }
                Phase::Beam => {
                    let (Some(caster), Some(_)) = (caster, caster_pos) else { continue };
                    let target = others.first().map(|(t, _)| *t).or_else(|| hits.first().map(|(t, _)| *t));
                    let Some(target) = target else { continue };
                    let parts = looks::beam(&mut painter, &step.name, caster, target, chest(&units, target), step.a, c1, c2);
                    casts.0.entry((caster, look.first)).or_default().channel.extend(parts);
                }
                Phase::Burst => {
                    let at = hits.first().map(|(_, p)| *p).or(go.source).or(go.dest).or(caster_pos);
                    if let Some(at) = at {
                        looks::trap_burst(&mut painter, &step.name, at, c1, c2);
                    }
                }
                _ => {}
            }
        }
    }
}

fn on_arrivals(
    mut commands: Commands,
    mut arrived: MessageReader<Arrived>,
    kit: Option<Res<Kit>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut cache: ResMut<MatCache>,
    mut rng: ResMut<Rng>,
    units: Query<(&GlobalTransform, Option<&NetEntity>)>,
) {
    let Some(kit) = kit else {
        arrived.clear();
        return;
    };
    let mut painter = Painter { commands: &mut commands, kit: &kit, mats: &mut mats, cache: &mut cache, rng: &mut rng, scale: 1.0 };
    for a in arrived.read() {
        match &a.arrival {
            Arrival::Impact { look, target } => {
                painter.scale = look.scale;
                let impacts: Vec<&Step> = look.step(Phase::Impact).collect();
                if impacts.is_empty() {
                    let (c1, c2) = look.colors(false);
                    looks::impact(&mut painter, "burst", *target, a.at, 0.0, c1, c2, None);
                }
                for step in impacts {
                    let (c1, c2) = look.step_colors(step);
                    let (pos, h) = match target.and_then(|t| units.get(t).ok().map(|(g, _)| (g.translation(), chest(&units, t)))) {
                        Some(x) => x,
                        None => (a.at, 0.0),
                    };
                    looks::impact(&mut painter, &step.name, *target, pos, h, c1, c2, None);
                }
            }
            Arrival::Land { name, c1, c2, radius } => {
                painter.scale = 1.0;
                looks::land(&mut painter, name, a.at, *c1, *c2, *radius);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn on_auras(
    mut commands: Commands,
    mut changes: MessageReader<AuraFieldsChanged>,
    table: Res<LookTable>,
    kit: Option<Res<Kit>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut cache: ResMut<MatCache>,
    mut rng: ResMut<Rng>,
    mut auras: ResMut<AuraLooks>,
    units: Query<(&GlobalTransform, Option<&NetEntity>)>,
) {
    let Some(kit) = kit else {
        changes.clear();
        return;
    };
    for change in changes.read() {
        let now: Vec<u32> = change.new[..48].to_vec();
        let had: Vec<u32> = change.old[..48].to_vec();
        // Ended: no rank of the spell is on the unit any more.
        let firsts_now: Vec<u32> = now.iter().filter_map(|id| table.spells.get(id).map(|l| l.first)).collect();
        for id in had.iter().filter(|id| **id != 0) {
            let Some(look) = table.spells.get(id) else { continue };
            if !firsts_now.contains(&look.first) {
                if let Some(root) = auras.0.remove(&(change.entity, look.first)) {
                    if let Ok(mut e) = commands.get_entity(root) {
                        e.despawn();
                    }
                }
            }
        }
        // Started.
        for id in now.iter().filter(|id| **id != 0) {
            let Some(look) = table.spells.get(id) else { continue };
            if !look.has(Phase::Aura) || auras.0.contains_key(&(change.entity, look.first)) {
                continue;
            }
            let height = units.get(change.entity).ok().and_then(|(_, n)| n.map(|n| n.scale)).unwrap_or(1.0) * 2.0;
            let mut painter = Painter { commands: &mut commands, kit: &kit, mats: &mut mats, cache: &mut cache, rng: &mut rng, scale: look.scale };
            let root = painter.holder(Transform::default(), Part::forever(look.scale), Some(change.entity));
            for step in look.step(Phase::Aura) {
                let (c1, c2) = look.step_colors(step);
                looks::aura(&mut painter, &step.name, root, change.entity, height, c1, c2);
            }
            auras.0.insert((change.entity, look.first), root);
        }
    }
    // Forget looks whose unit is gone (their parts went with it).
    auras.0.retain(|(unit, _), _| units.contains(*unit));
}

/// Trap objects and summoned creatures carry their spell's look while they exist.
#[allow(clippy::too_many_arguments)]
fn on_objects(
    mut commands: Commands,
    created: Query<(Entity, &NetEntity, &ObjectStore), Added<ObjectStore>>,
    table: Res<LookTable>,
    kit: Option<Res<Kit>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut cache: ResMut<MatCache>,
    mut rng: ResMut<Rng>,
) {
    let Some(kit) = kit else { return };
    for (entity, net, store) in &created {
        let Some(entry) = store.0.object_entry() else { continue };
        let look = match net.kind {
            EntityKind::GameObject => table.objects.get(&entry),
            EntityKind::Unit => table.creatures.get(&entry),
            _ => None,
        };
        let Some(look) = look else { continue };
        let mut painter = Painter { commands: &mut commands, kit: &kit, mats: &mut mats, cache: &mut cache, rng: &mut rng, scale: look.scale };
        let root = painter.holder(Transform::default(), Part::forever(look.scale), Some(entity));
        for step in look.step(Phase::Aura) {
            let (c1, c2) = look.step_colors(step);
            looks::aura(&mut painter, &step.name, root, entity, 2.0 * net.scale.max(0.5), c1, c2);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn watch_dashes(
    mut commands: Commands,
    time: Res<Time>,
    kit: Option<Res<Kit>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut cache: ResMut<MatCache>,
    mut rng: ResMut<Rng>,
    units: Query<&GlobalTransform>,
    mut watches: Query<(Entity, &mut DashWatch)>,
) {
    let Some(kit) = kit else { return };
    let dt = time.delta_secs();
    for (entity, mut watch) in &mut watches {
        watch.age += dt;
        let Ok(unit) = units.get(watch.unit) else {
            commands.entity(entity).despawn();
            continue;
        };
        let pos = unit.translation();
        let moved = pos.distance(watch.start);
        if moved > 2.5 || watch.age > 1.2 {
            if moved > 2.5 {
                let (c1, c2) = watch.look.colors(false);
                let mut painter = Painter { commands: &mut commands, kit: &kit, mats: &mut mats, cache: &mut cache, rng: &mut rng, scale: watch.look.scale };
                looks::dash_end(&mut painter, &watch.name, watch.start, pos, watch.unit, c1, c2);
            }
            commands.entity(entity).despawn();
        }
    }
}

fn remember_positions(units: Query<(Entity, &GlobalTransform), With<NetEntity>>, mut last: ResMut<LastPositions>) {
    last.0.clear();
    for (entity, g) in &units {
        last.0.insert(entity, g.translation());
    }
}
