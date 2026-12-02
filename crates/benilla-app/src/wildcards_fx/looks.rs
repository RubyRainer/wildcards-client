//! The looks: what each named effect in `class_fx.tsv` puts in the world. Every look is built from
//! the kit's pieces in the class's two colours (`c1` the class colour, `c2` its second colour).

use std::f32::consts::{PI, TAU};

use bevy::prelude::*;

use super::kit::{Anchor, Blend, Flight, Follow, Kit, Link, Links, MatCache, Orbit, Painter, Part, Pop, Rng, Shape, Spray, Strip, Tex};
use super::Arrival;

/// A class colour at a strength: glowing parts add up, so 1.0 is already bright.
fn bright(c: LinearRgba, k: f32) -> LinearRgba {
    LinearRgba::new(c.red * k, c.green * k, c.blue * k, c.alpha)
}

fn with_alpha(c: LinearRgba, a: f32) -> LinearRgba {
    LinearRgba::new(c.red, c.green, c.blue, a)
}

const WHITE: LinearRgba = LinearRgba::new(1.0, 1.0, 1.0, 1.0);

fn sparks(c: LinearRgba, c2: LinearRgba) -> Spray {
    Spray {
        size: (0.12, 0.28),
        life: (0.3, 0.7),
        speed: (3.0, 8.0),
        gravity: 6.0,
        grow: 0.2,
        color2: c2,
        ..Spray::glow(bright(c, 1.6))
    }
}

fn motes(c: LinearRgba) -> Spray {
    Spray {
        size: (0.15, 0.3),
        life: (0.8, 1.5),
        speed: (0.0, 0.4),
        lift: Vec3::Y * 1.2,
        grow: 0.2,
        ..Spray::glow(c)
    }
}

fn smoke(c: LinearRgba) -> Spray {
    Spray {
        tex: Tex::Smoke,
        blend: Blend::Solid,
        size: (1.0, 1.8),
        life: (0.8, 1.4),
        speed: (0.3, 1.6),
        lift: Vec3::Y * 0.6,
        grow: 2.2,
        ..Spray::glow(with_alpha(c, 0.75))
    }
}

/// A flat ring rolling out over the ground to `radius`.
fn shockwave(p: &mut Painter, at: Vec3, radius: f32, c: LinearRgba, life: f32) {
    p.part(
        Shape::Ground,
        Transform::from_translation(at + Vec3::Y * 0.15),
        bright(c, 1.5),
        Tex::Ring,
        Blend::Glow,
        Part::new(life, 0.5).grow(radius * 4.4).fades(0.0, life * 0.6).own(1.0),
        None,
    );
}

/// A quick bright glow.
fn flash(p: &mut Painter, at: Vec3, size: f32, c: LinearRgba) {
    p.sprite(at, Tex::Glow, bright(c, 2.0), Part::new(0.35, size * 0.6).grow(1.8).fades(0.0, 0.3).own(1.0), None);
    p.sprite(at, Tex::Star, WHITE, Part::new(0.25, size * 0.8).grow(1.5).fades(0.0, 0.2), None);
}

/// A glowing ball with a halo and a trail, for projectiles.
fn orb(p: &mut Painter, parent: Entity, size: f32, c1: LinearRgba, c2: LinearRgba) {
    p.part(Shape::Sphere, Transform::default(), bright(c1, 1.3), Tex::None, Blend::Glow, Part::forever(size * 0.5), Some(parent));
    p.sprite(Vec3::ZERO, Tex::Glow, c2, Part::forever(size * 1.6).flicker(0.2).own(0.9), Some(parent));
    p.emitter(Transform::default(), 45.0, Spray { size: (size * 0.5, size * 0.9), life: (0.25, 0.45), speed: (0.0, 0.3), grow: 0.1, color2: c2, ..Spray::glow(c1) }, f32::INFINITY, Some(parent));
}

fn mesh_bit(p: &mut Painter, parent: Entity, shape: Shape, t: Transform, size: Vec3, c: LinearRgba, blend: Blend) -> Entity {
    let part = Part::forever(1.0).sized(size, size).fades(0.0, 0.0);
    p.part(shape, t, c, Tex::None, blend, part, Some(parent))
}

// ---------------------------------------------------------------------------
// Precast
// ---------------------------------------------------------------------------

pub(super) fn precast(p: &mut Painter, name: &str, caster: Entity, c1: LinearRgba, c2: LinearRgba) -> Vec<Entity> {
    match name {
        "ice_spike" => {
            // A spike of ice forms over the caster's head.
            let holder = p.holder(Transform::from_xyz(0.0, 3.2, 0.0), Part::forever(1.0), Some(caster));
            p.commands.entity(holder).insert(Pop(1.6));
            p.part(Shape::Gem, Transform::from_rotation(Quat::from_rotation_z(PI / 2.0)), bright(c1, 1.2), Tex::None, Blend::Glow,
                Part::forever(1.0).sized(Vec3::new(0.5, 2.4, 0.5), Vec3::new(0.5, 2.4, 0.5)).spin(Vec3::new(0.0, 1.5, 0.0)), Some(holder));
            p.emitter(Transform::default(), 18.0, Spray { spread: 0.8, size: (0.15, 0.3), life: (0.5, 0.9), lift: Vec3::Y * -0.4, ..Spray::glow(c2) }, f32::INFINITY, Some(holder));
            vec![holder]
        }
        "hands" => {
            // The spell's light gathers in the caster's hands (the card spells' casts).
            let holder = p.holder(Transform::default(), Part::forever(1.0), Some(caster));
            for side in [-0.4f32, 0.4] {
                p.sprite(Vec3::new(side, 1.15, -0.3), Tex::Glow, bright(c1, 1.4), Part::forever(0.7).flicker(0.3).own(0.9), Some(holder));
            }
            p.emitter(Transform::from_xyz(0.0, 1.15, -0.3), 18.0,
                Spray { spread: 0.45, size: (0.12, 0.24), life: (0.4, 0.7), lift: Vec3::Y * 0.7, speed: (0.0, 0.3), color2: c2, ..Spray::glow(c1) },
                f32::INFINITY, Some(holder));
            vec![holder]
        }
        _ => Vec::new(),
    }
}

// ---------------------------------------------------------------------------
// Cast: at the caster as the spell goes off
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
pub(super) fn cast(p: &mut Painter, name: &str, caster: Entity, pos: Vec3, facing: Vec3, c1: LinearRgba, c2: LinearRgba, a: f32, targets: &[Vec3]) {
    debug!("wildcards_fx: cast look {name} at {pos:?}");
    let yaw = Quat::from_rotation_arc(Vec3::NEG_Z, facing);
    match name {
        "arc" => {
            // A swoosh in front of the caster at weapon height.
            let holder = p.holder(Transform::from_translation(pos + Vec3::Y * 1.2 + facing * 0.9).with_rotation(yaw), Part::new(0.45, 1.0).spin(Vec3::new(0.0, -11.0, 0.0)), None);
            p.part(Shape::Ground, Transform::from_rotation(Quat::from_rotation_z(0.25)), bright(c1, 1.8), Tex::Arc, Blend::Glow,
                Part::new(0.45, 4.8).grow(1.25).fades(0.0, 0.3).own(1.0), Some(holder));
            p.part(Shape::Ground, Transform::from_rotation(Quat::from_rotation_z(-0.2)), bright(c2, 1.4), Tex::Arc, Blend::Glow,
                Part::new(0.4, 3.6).grow(1.3).fades(0.0, 0.3).own(0.9), Some(holder));
            p.burst(pos + Vec3::Y * 1.2 + facing * 1.6, 16, &Spray { speed: (3.0, 7.0), ..sparks(c1, c2) });
        }
        "ring" => {
            let radius = if a > 0.0 { a } else { 8.0 };
            shockwave(p, pos, radius, c1, 0.55);
            shockwave(p, pos, radius * 0.7, c2, 0.4);
            p.burst(pos + Vec3::Y * 0.3, 24, &Spray { spread: radius * 0.5, outward: true, speed: (3.0, 7.0), gravity: 3.0, ..sparks(c1, c2) });
            p.burst(pos, 10, &Spray { spread: radius * 0.4, ..smoke(with_alpha(rgb(0.5, 0.42, 0.32), 0.5)) });
        }
        "shell" => {
            // A ripple of the class colour bursting out of the caster.
            p.part(Shape::Sphere, Transform::from_translation(pos + Vec3::Y * 1.0), c1, Tex::None, Blend::Glow,
                Part::new(0.45, 1.0).grow(10.0).fades(0.0, 0.4).own(0.45), None);
            p.burst(pos + Vec3::Y * 1.0, 16, &sparks(c1, c2));
        }
        "bell" => {
            // A giant see-through bell drops over the caster and rings.
            let holder = p.holder(Transform::from_translation(pos + Vec3::Y * 6.0), Part::new(1.3, 1.0).vel(Vec3::Y * -22.0).drag(0.0), None);
            p.commands.entity(holder).insert(StopAt(pos.y));
            p.part(Shape::Bell, Transform::default(), with_alpha(c1, 1.0), Tex::None, Blend::Glow,
                Part::new(1.3, 3.0).fades(0.0, 0.5).own(0.35).bare(), Some(holder));
            p.part(Shape::Bell, Transform::from_scale(Vec3::splat(1.02)), with_alpha(bright(c1, 0.8), 0.25), Tex::None, Blend::Solid,
                Part::new(1.3, 3.0).fades(0.0, 0.5).own(0.25), Some(holder));
            p.commands.spawn((Timed { at: 0.27, what: Later::Ring { radius: 10.0, c1, c2 }, pos }, Part::new(0.5, 1.0), Transform::default()));
        }
        "howl" => {
            // A spirit wolf's head rises out of the caster and howls.
            let holder = p.holder(Transform::from_translation(pos + Vec3::Y * 2.2).with_rotation(yaw), Part::new(1.1, 1.0).vel(Vec3::Y * 1.6).fades(0.1, 0.5), None);
            beast_head(p, holder, c1, 1.0);
            shockwave(p, pos, 7.0, c1, 0.6);
            p.burst(pos + Vec3::Y * 2.0, 18, &Spray { speed: (2.0, 6.0), ..motes(c2) });
        }
        "knife_ring" => {
            let radius = if a > 0.0 { a } else { 10.0 };
            for i in 0..16 {
                let ang = i as f32 / 16.0 * TAU;
                let dir = Vec3::new(ang.cos(), 0.0, ang.sin());
                let knife = p.holder(Transform::from_translation(pos + Vec3::Y * 1.1).with_rotation(Quat::from_rotation_arc(Vec3::Y, dir)),
                    Part::new(radius / 16.0, 1.0).vel(dir * 16.0).spin(Vec3::new(0.0, 18.0, 0.0)), None);
                mesh_bit(p, knife, Shape::Cube, Transform::default(), Vec3::new(0.22, 1.3, 0.05), bright(rgb(0.85, 0.8, 1.0), 1.2), Blend::Glow);
                p.sprite(Vec3::ZERO, Tex::Glow, c1, Part::forever(1.4), Some(knife));
                p.emitter(Transform::default(), 40.0, Spray { size: (0.3, 0.5), life: (0.2, 0.35), speed: (0.0, 0.2), color2: c2, ..Spray::glow(c1) }, f32::INFINITY, Some(knife));
            }
            shockwave(p, pos, radius, c1, 0.6);
        }
        "wisps_in" => {
            // Green wisps fly from every enemy hit into the caster.
            for &from in targets {
                let wisp = p.holder(Transform::from_translation(from), Part::new(3.0, 1.0), None);
                orb(p, wisp, 0.35, c1, c2);
                p.commands.entity(wisp).insert(Flight { from, to: Anchor::Unit(caster, 1.2), speed: 9.0, arc: 1.5, t: 0.0, dur: 0.0, align: false, arrive: None });
            }
            p.burst(pos + Vec3::Y * 1.2, 14, &motes(c1));
        }
        "starstorm" => {
            let radius = if a > 0.0 { a } else { 10.0 };
            for _ in 0..14 {
                let at = pos + p.rng.disc(radius);
                let from = at + Vec3::new(p.rng.signed() * 2.0, 14.0 + p.rng.next() * 4.0, p.rng.signed() * 2.0);
                let star = p.holder(Transform::from_translation(from), Part::new(3.0, 1.0), None);
                p.sprite(Vec3::ZERO, Tex::Star, bright(c1, 1.8), Part::forever(1.0).spin(Vec3::new(0.0, 0.0, 4.0)), Some(star));
                p.emitter(Transform::default(), 30.0, Spray { size: (0.3, 0.5), life: (0.2, 0.4), ..Spray::glow(c1) }, f32::INFINITY, Some(star));
                let land = Arrival::Land { name: "star", c1, c2, radius: 1.5 };
                p.commands.entity(star).insert(Flight { from, to: Anchor::Point(at), speed: 26.0 + p.rng.next() * 8.0, arc: 0.0, t: -p.rng.next() * 0.5, dur: 0.0, align: false, arrive: Some(land) });
            }
            vines(p, pos, radius * 0.8, 9, rgb(0.25, 0.85, 0.3));
        }
        _ => {
            flash(p, pos + Vec3::Y * 1.2, 2.0, c1);
        }
    }
}

/// Parts that fall and stop at a height (the bell).
#[derive(Component)]
pub(super) struct StopAt(pub(super) f32);

fn rgb(r: f32, g: f32, b: f32) -> LinearRgba {
    Color::srgb(r, g, b).to_linear()
}

// ---------------------------------------------------------------------------
// Missiles
// ---------------------------------------------------------------------------

pub(super) fn missile(p: &mut Painter, name: &str, from: Vec3, to: Anchor, c1: LinearRgba, c2: LinearRgba, arrival: Arrival) {
    let holder = p.holder(Transform::from_translation(from), Part::new(4.0, 1.0), None);
    let (speed, arc) = match name {
        "hammer" => {
            let head = p.holder(Transform::default(), Part::forever(1.0).spin(Vec3::new(14.0, 0.0, 0.0)), Some(holder));
            mesh_bit(p, head, Shape::Cube, Transform::from_xyz(0.0, 0.35, 0.0), Vec3::new(0.7, 0.35, 0.35), bright(c1, 1.5), Blend::Glow);
            mesh_bit(p, head, Shape::Cylinder, Transform::from_xyz(0.0, -0.1, 0.0), Vec3::new(0.12, 0.9, 0.12), bright(c2, 1.2), Blend::Glow);
            p.sprite(Vec3::ZERO, Tex::Glow, c1, Part::forever(1.6).own(0.7), Some(holder));
            p.emitter(Transform::default(), 40.0, Spray { size: (0.35, 0.6), life: (0.3, 0.5), color2: c2, ..Spray::glow(c1) }, f32::INFINITY, Some(holder));
            (24.0, 0.8)
        }
        "arrow" | "barb" | "spear" | "spirit_spear" => {
            let (len, width, tip) = match name {
                "arrow" => (1.1, 0.06, 0.18),
                "barb" => (1.0, 0.07, 0.25),
                _ => (2.4, 0.09, 0.3),
            };
            mesh_bit(p, holder, Shape::Cylinder, Transform::default(), Vec3::new(width, len, width), bright(c1, 1.3), Blend::Glow);
            mesh_bit(p, holder, Shape::Cone, Transform::from_xyz(0.0, len * 0.5 + tip * 0.4, 0.0), Vec3::new(tip, tip * 1.8, tip), bright(c2, 1.6), Blend::Glow);
            p.sprite(Vec3::Y * len * 0.4, Tex::Glow, c1, Part::forever(1.2).own(0.8), Some(holder));
            let trail = if name == "spirit_spear" { 60.0 } else { 40.0 };
            p.emitter(Transform::from_xyz(0.0, -len * 0.4, 0.0), trail, Spray { size: (0.2, 0.4), life: (0.25, 0.5), color2: c2, ..Spray::glow(c1) }, f32::INFINITY, Some(holder));
            if name == "barb" {
                p.emitter(Transform::default(), 25.0, Spray { size: (0.12, 0.2), life: (0.4, 0.7), gravity: 9.0, ..Spray::glow(c2) }, f32::INFINITY, Some(holder));
            }
            (if name == "arrow" { 40.0 } else { 32.0 }, 0.4)
        }
        "crystal" | "ice_spike" => {
            let big = name == "ice_spike";
            let size = if big { Vec3::new(0.45, 2.2, 0.45) } else { Vec3::new(0.3, 0.9, 0.3) };
            let gem = p.holder(Transform::default(), Part::forever(1.0).spin(Vec3::new(0.0, 9.0, 0.0)), Some(holder));
            mesh_bit(p, gem, Shape::Gem, Transform::default(), size, bright(c1, 1.4), Blend::Glow);
            p.sprite(Vec3::ZERO, Tex::Glow, c2, Part::forever(if big { 2.2 } else { 1.3 }).own(0.7), Some(holder));
            p.emitter(Transform::default(), 45.0, Spray { size: (0.15, 0.35), life: (0.3, 0.5), color2: c2, ..Spray::glow(c1) }, f32::INFINITY, Some(holder));
            (if big { 28.0 } else { 26.0 }, 0.3)
        }
        "fel_fireball" => {
            orb(p, holder, 0.8, c1, c2);
            p.sprite(Vec3::Y * 0.1, Tex::Skull, bright(c1, 1.3), Part::forever(0.8).flicker(0.3).own(0.9), Some(holder));
            p.emitter(Transform::default(), 35.0, Spray { size: (0.5, 0.9), life: (0.3, 0.6), lift: Vec3::Y * 1.5, ..Spray::glow(bright(c1, 0.8)) }, f32::INFINITY, Some(holder));
            (22.0, 0.5)
        }
        "thorns" => {
            for i in 0..3 {
                let x = (i as f32 - 1.0) * 0.3;
                mesh_bit(p, holder, Shape::Cone, Transform::from_xyz(x, -0.2 * (i as f32 - 1.0).abs(), 0.0), Vec3::new(0.12, 0.6, 0.12), bright(c1, 1.5), Blend::Glow);
            }
            p.emitter(Transform::default(), 35.0, Spray { tex: Tex::Leaf, size: (0.2, 0.35), life: (0.4, 0.7), gravity: 2.0, ..Spray::glow(c1) }, f32::INFINITY, Some(holder));
            (30.0, 0.4)
        }
        _ => {
            orb(p, holder, 0.6, c1, c2);
            (24.0, 0.4)
        }
    };
    let align = !matches!(name, "orb" | "fel_fireball");
    p.commands.entity(holder).insert(Flight { from, to, speed, arc, t: 0.0, dur: 0.0, align, arrive: Some(arrival) });
}

// ---------------------------------------------------------------------------
// Impacts: on a unit the spell hit
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
pub(super) fn impact(p: &mut Painter, name: &str, target: Option<Entity>, pos: Vec3, chest: f32, c1: LinearRgba, c2: LinearRgba, caster: Option<Vec3>) {
    let chest = if chest > 0.0 { chest } else { 1.2 };
    let at = pos + Vec3::Y * chest;
    match name {
        "shards" => {
            // Steel shards burst out with red sparks.
            for _ in 0..10 {
                let dir = p.rng.dir(0.3);
                let speed = p.rng.range(5.0, 10.0);
                let shard = p.holder(Transform::from_translation(at).with_rotation(Quat::from_rotation_arc(Vec3::Y, dir)),
                    Part::new(0.6, 1.0).vel(dir * speed).gravity(9.0).spin(Vec3::new(9.0, 0.0, 5.0)), None);
                mesh_bit(p, shard, Shape::Gem, Transform::default(), Vec3::new(0.12, 0.5, 0.08), bright(c1, 1.3), Blend::Glow);
            }
            p.burst(at, 14, &sparks(c2, c2));
        }
        "flash" | "sparkle" => {
            flash(p, at, 2.5, c1);
            p.burst(at, 16, &Spray { speed: (1.0, 4.0), ..motes(c2) });
        }
        "burst" | "stars" => {
            flash(p, at, 1.8, c1);
            p.burst(at, 18, &sparks(c1, c2));
            if name == "stars" {
                stun_stars(p, target, pos, chest * 1.75, c1);
            }
        }
        "falcon" => {
            // A spirit falcon swoops from above onto the target.
            let from = at + Vec3::new(p.rng.signed() * 4.0, 12.0, p.rng.signed() * 4.0);
            let bird = p.holder(Transform::from_translation(from), Part::new(2.0, 1.9), None);
            falcon(p, bird, c1, c2);
            let to = match target {
                Some(t) => Anchor::Unit(t, chest),
                None => Anchor::Point(at),
            };
            p.commands.entity(bird).insert(Flight { from, to, speed: 26.0, arc: 0.0, t: 0.0, dur: 0.0, align: true, arrive: Some(Arrival::Land { name: "feathers", c1, c2, radius: 1.0 }) });
        }
        "shatter" => {
            for _ in 0..12 {
                let dir = p.rng.dir(0.0);
                let speed = p.rng.range(4.0, 9.0);
                let shard = p.holder(Transform::from_translation(at).with_rotation(Quat::from_rotation_arc(Vec3::Y, dir)),
                    Part::new(0.7, 1.0).vel(dir * speed).gravity(10.0).spin(Vec3::new(7.0, 3.0, 0.0)), None);
                mesh_bit(p, shard, Shape::Gem, Transform::default(), Vec3::new(0.18, 0.45, 0.18), bright(c1, 1.4), Blend::Glow);
            }
            flash(p, at, 2.5, c2);
        }
        "splash" => {
            p.burst(at, 26, &Spray { size: (0.2, 0.4), speed: (3.0, 7.0), gravity: 12.0, life: (0.4, 0.8), color2: c2, ..Spray::glow(c1) });
            shockwave(p, pos, 3.0, c1, 0.5);
            flash(p, at, 1.8, c2);
        }
        "leaves" | "petals" => {
            let tex = if name == "leaves" { Tex::Leaf } else { Tex::Petal };
            p.burst(at, 18, &Spray { tex, size: (0.3, 0.5), speed: (2.0, 5.0), gravity: 2.5, life: (0.8, 1.4), color2: c2, ..Spray::glow(c1) });
            flash(p, at, 1.6, c1);
        }
        "sparks" => {
            p.burst(at, 20, &Spray { size: (0.1, 0.22), speed: (4.0, 9.0), gravity: 4.0, life: (0.2, 0.4), color2: WHITE, ..Spray::glow(bright(c2, 1.5)) });
            flash(p, at, 1.4, c1);
            for _ in 0..3 {
                let end = at + p.rng.dir(0.0) * 1.6;
                zap(p, Anchor::Point(at), Anchor::Point(end), c2, 0.15);
            }
        }
        "crescent" => {
            // A violet crescent moon flashes behind the target, then the slash.
            let behind = caster.map(|c| (pos - c).normalize_or(Vec3::Z) * Vec3::new(1.0, 0.0, 1.0)).unwrap_or(Vec3::Z);
            p.sprite(at + behind * 1.2 + Vec3::Y * 0.6, Tex::Crescent, bright(c1, 1.6), Part::new(0.9, 3.5).grow(1.3).fades(0.05, 0.5).own(1.0), None);
            p.burst(at, 20, &sparks(c1, c2));
        }
        "vines" => vines(p, pos, 1.2, 5, c1),
        "spear_stuck" => {
            // The spear stays stuck in the ground beside the target.
            let side = Vec3::new(p.rng.signed(), 0.0, p.rng.signed()).normalize_or(Vec3::X) * 0.9;
            let tilt = Quat::from_rotation_arc(Vec3::Y, (Vec3::Y * 2.0 + side).normalize());
            let spear = p.holder(Transform::from_translation(pos + side + Vec3::Y * 0.8).with_rotation(tilt), Part::new(4.0, 1.0).fades(0.0, 0.6), None);
            mesh_bit(p, spear, Shape::Cylinder, Transform::default(), Vec3::new(0.09, 2.2, 0.09), bright(c1, 1.2), Blend::Glow);
            p.sprite(Vec3::ZERO, Tex::Glow, c1, Part::forever(1.5).own(0.4), Some(spear));
            p.burst(pos + side, 12, &sparks(c1, c2));
        }
        "poison" => {
            p.burst(at, 10, &Spray { size: (0.4, 0.7), speed: (0.5, 1.5), life: (0.6, 1.0), lift: Vec3::Y * 0.5, ..smoke(with_alpha(c1, 0.6)) });
        }
        _ => flash(p, at, 2.0, c1),
    }
}

fn zap(p: &mut Painter, a: Anchor, b: Anchor, c: LinearRgba, life: f32) {
    let n = 5;
    for i in 0..n {
        let e = p.strip(a, b, 0.25, bright(c, 1.8), Tex::Streak, Part::new(life, 1.0).fades(0.0, life * 0.5).flicker(0.4).own(1.0));
        p.commands.entity(e).insert(Strip { a, b, width: 0.25, wave: 0.0, segment: Some((i, n, 0.6)) });
    }
}

fn stun_stars(p: &mut Painter, target: Option<Entity>, pos: Vec3, height: f32, c: LinearRgba) {
    let holder = match target {
        Some(t) => p.holder(Transform::default(), Part::new(2.0, 1.0), Some(t)),
        None => p.holder(Transform::from_translation(pos), Part::new(2.0, 1.0), None),
    };
    for i in 0..4 {
        let star = p.sprite(Vec3::ZERO, Tex::Star, bright(c, 1.6), Part::forever(0.5), Some(holder));
        p.commands.entity(star).insert(Orbit { radius: 0.6, speed: 1.2, height, phase: i as f32 * TAU / 4.0, bob: 0.08, face: false });
    }
}

fn vines(p: &mut Painter, center: Vec3, radius: f32, count: u32, c: LinearRgba) {
    let green = rgb(0.2, 0.55, 0.15);
    for i in 0..count {
        let ang = i as f32 / count as f32 * TAU + p.rng.signed() * 0.3;
        let base = center + Vec3::new(ang.cos(), 0.0, ang.sin()) * radius * p.rng.range(0.5, 1.0);
        let lean = Vec3::new(-ang.cos(), 0.0, -ang.sin()) * 0.4;
        let vine = p.holder(Transform::from_translation(base), Part::new(1.6, 1.0).fades(0.0, 0.5), None);
        p.commands.entity(vine).insert(Pop(0.25));
        let segments = 6;
        let mut point = Vec3::ZERO;
        for s in 0..segments {
            let dir = (Vec3::Y + lean * (s as f32 * 0.35) + Vec3::new((s as f32 * 1.7).sin() * 0.3, 0.0, (s as f32 * 1.3).cos() * 0.3)).normalize();
            let len = 0.45;
            let mid = point + dir * len * 0.5;
            let w = 0.16 * (1.0 - s as f32 / segments as f32 * 0.7);
            mesh_bit(p, vine, Shape::Cylinder, Transform::from_translation(mid).with_rotation(Quat::from_rotation_arc(Vec3::Y, dir)), Vec3::new(w, len, w), with_alpha(green, 0.95), Blend::Solid);
            point += dir * len;
        }
        p.sprite(point, Tex::Leaf, bright(c, 1.2), Part::forever(0.5), Some(vine));
    }
    p.burst(center + Vec3::Y * 0.5, 14, &Spray { tex: Tex::Leaf, spread: radius, size: (0.25, 0.4), speed: (1.0, 3.0), gravity: 2.0, life: (0.8, 1.3), ..Spray::glow(c) });
}

// ---------------------------------------------------------------------------
// Ground: at the point the spell was cast at
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
pub(super) fn ground(p: &mut Painter, name: &str, at: Vec3, caster: Option<Vec3>, radius: f32, secs: f32, c1: LinearRgba, c2: LinearRgba) {
    let radius = if radius > 0.0 { radius } else { 8.0 };
    let secs = if secs > 0.0 { secs } else { 6.0 };
    let floor = at + Vec3::Y * 0.12;
    match name {
        // A quake is the cracks at the caster's own feet ([`super::at_feet`]).
        "cracks" | "quake" => {
            let turn = p.rng.range(0.0, TAU);
            p.part(Shape::Ground, Transform::from_translation(floor).with_rotation(Quat::from_rotation_y(turn)), bright(c1, 1.6), Tex::Cracks, Blend::Glow,
                Part::new(2.5, radius * 2.6).fades(0.0, 1.5).own(1.0), None);
            shockwave(p, at, radius, c1, 0.45);
            p.burst(at + Vec3::Y * 0.3, 20, &Spray { spread: radius * 0.6, speed: (2.0, 6.0), gravity: 6.0, ..sparks(c1, c2) });
            p.burst(at, 8, &Spray { spread: radius * 0.5, ..smoke(with_alpha(rgb(0.4, 0.35, 0.3), 0.5)) });
        }
        "rune_circle" | "flower_field" | "dome" => {
            let tex = if name == "flower_field" { Tex::Spiral } else { Tex::RuneCircle };
            let disc = p.part(Shape::Ground, Transform::from_translation(floor), bright(c1, 1.3), tex, Blend::Glow,
                Part::new(secs, radius * 2.0).fades(0.4, 0.8).spin(Vec3::new(0.0, 0.25, 0.0)).own(0.9), None);
            let _ = disc;
            let rate = radius * radius * 0.6;
            let spray = if name == "flower_field" {
                Spray { tex: Tex::Petal, spread: radius, size: (0.25, 0.45), life: (1.5, 2.5), lift: Vec3::Y * 0.9, speed: (0.0, 0.3), color2: c2, ..Spray::glow(c1) }
            } else {
                Spray { spread: radius, ..motes(c2) }
            };
            p.emitter(Transform::from_translation(at), rate, spray, secs, None);
            if name == "flower_field" {
                for _ in 0..((radius * 2.0) as u32 + 8) {
                    let spot = floor + p.rng.disc(radius * 0.9);
                    flower(p, spot, c1, c2, secs);
                }
            }
            if name == "dome" {
                p.part(Shape::Dome, Transform::from_translation(at), with_alpha(c1, 1.0), Tex::None, Blend::Glow,
                    Part::new(secs, radius).fades(0.5, 0.8).own(0.09).bare(), None);
                for i in 0..6 {
                    let ang = i as f32 / 6.0 * TAU;
                    let base = at + Vec3::new(ang.cos(), 0.0, ang.sin()) * radius * 0.92;
                    p.part(Shape::Cylinder, Transform::from_translation(base + Vec3::Y * 3.0), bright(c2, 1.2), Tex::None, Blend::Glow,
                        Part::new(secs, 1.0).sized(Vec3::new(0.35, 6.0, 0.35), Vec3::new(0.35, 6.0, 0.35)).fades(0.5, 0.8).own(0.5), None);
                }
            }
        }
        "hammer_fall" => {
            let from = at + Vec3::Y * 16.0;
            let holder = p.holder(Transform::from_translation(from), Part::new(3.0, 1.0), None);
            let head = p.holder(Transform::default(), Part::forever(1.0), Some(holder));
            mesh_bit(p, head, Shape::Cube, Transform::from_xyz(0.0, -1.0, 0.0), Vec3::new(3.6, 1.8, 1.8), bright(c1, 1.5), Blend::Glow);
            mesh_bit(p, head, Shape::Cylinder, Transform::from_xyz(0.0, 1.6, 0.0), Vec3::new(0.5, 4.0, 0.5), bright(c2, 1.2), Blend::Glow);
            p.sprite(Vec3::ZERO, Tex::Glow, c1, Part::forever(6.0).own(0.6), Some(holder));
            p.emitter(Transform::default(), 50.0, Spray { spread: 1.0, size: (0.6, 1.0), life: (0.3, 0.6), color2: c2, ..Spray::glow(c1) }, f32::INFINITY, Some(holder));
            p.commands.entity(holder).insert(Flight { from, to: Anchor::Point(at + Vec3::Y * 1.0), speed: 34.0, arc: 0.0, t: 0.0, dur: 0.0, align: false,
                arrive: Some(Arrival::Land { name: "hammer", c1, c2, radius }) });
        }
        "comet" => {
            let side = caster.map(|c| (c - at) * Vec3::new(1.0, 0.0, 1.0)).unwrap_or(Vec3::X).normalize_or(Vec3::X);
            let from = at + Vec3::Y * 22.0 + side * 10.0;
            let holder = p.holder(Transform::from_translation(from), Part::new(3.0, 1.0), None);
            orb(p, holder, 2.0, c1, WHITE);
            p.emitter(Transform::default(), 70.0, Spray { spread: 0.6, size: (0.8, 1.4), life: (0.4, 0.8), color2: rgb(1.0, 0.5, 0.15), ..Spray::glow(c1) }, f32::INFINITY, Some(holder));
            p.commands.entity(holder).insert(Flight { from, to: Anchor::Point(at), speed: 40.0, arc: 0.0, t: 0.0, dur: 0.0, align: false,
                arrive: Some(Arrival::Land { name: "comet", c1, c2, radius }) });
        }
        "arrow_burst" | "arrow_storm" | "starfall" | "meteor_rain" | "storm" => {
            let kind = match name {
                "arrow_burst" | "arrow_storm" => RainKind::Arrows,
                "starfall" => RainKind::Stars,
                "meteor_rain" => RainKind::Meteors,
                _ => RainKind::Bolts,
            };
            let (life, rate) = if name == "arrow_burst" { (0.5, 60.0) } else { (secs, match kind { RainKind::Arrows => 26.0, RainKind::Stars => 9.0, RainKind::Meteors => 5.0, RainKind::Bolts => 3.5, RainKind::Inward => 40.0 }) };
            p.commands.spawn((Rain { center: at, radius, rate, acc: 1.0, kind, c1, c2 }, Part::new(life, 1.0), Transform::from_translation(at)));
            if kind == RainKind::Bolts {
                // A dark swirling cloud over the area.
                for i in 0..10 {
                    let off = p.rng.disc(radius * 0.8);
                    let puff = p.part(Shape::Quad, Transform::from_translation(at + Vec3::Y * 11.0 + off), with_alpha(rgb(0.12, 0.16, 0.3), 0.85), Tex::Smoke, Blend::Solid,
                        Part::new(secs + 0.5, radius * 0.9).fades(0.6, 0.8).spin(Vec3::new(0.0, 0.0, 0.3 + i as f32 * 0.05)).own(0.85), None);
                    let _ = puff;
                }
                p.part(Shape::Ground, Transform::from_translation(floor), bright(c1, 0.8), Tex::Spiral, Blend::Glow, Part::new(secs, radius * 2.0).fades(0.5, 0.8).spin(Vec3::new(0.0, 1.2, 0.0)).own(0.6), None);
            }
            if name == "arrow_burst" {
                shockwave(p, at, radius, c1, 0.6);
            } else {
                p.part(Shape::Ground, Transform::from_translation(floor), c1, Tex::Ring, Blend::Glow, Part::new(secs, radius * 2.2).fades(0.3, 0.6).own(0.6), None);
            }
        }
        "smoke_bomb" => {
            // A bomb arcs from the caster, then a black-violet smoke blast.
            let from = caster.unwrap_or(at) + Vec3::Y * 1.6;
            let bomb = p.holder(Transform::from_translation(from), Part::new(3.0, 1.0), None);
            mesh_bit(p, bomb, Shape::Sphere, Transform::default(), Vec3::splat(0.45), with_alpha(rgb(0.08, 0.05, 0.1), 1.0), Blend::Solid);
            p.emitter(Transform::from_xyz(0.0, 0.3, 0.0), 30.0, Spray { size: (0.12, 0.22), life: (0.2, 0.35), ..Spray::glow(rgb(1.0, 0.6, 0.2)) }, f32::INFINITY, Some(bomb));
            p.commands.entity(bomb).insert(Flight { from, to: Anchor::Point(at), speed: 22.0, arc: 4.0, t: 0.0, dur: 0.0, align: false,
                arrive: Some(Arrival::Land { name: "smoke", c1, c2, radius }) });
        }
        "stone_hands" | "fel_claws" => {
            let fel = name == "fel_claws";
            let color = if fel { c1 } else { rgb(0.5, 0.48, 0.45) };
            for _ in 0..((radius * 0.9) as u32 + 4) {
                let spot = at + p.rng.disc(radius * 0.85);
                hand(p, spot, color, fel, 4.2);
            }
            p.part(Shape::Ground, Transform::from_translation(floor), if fel { bright(c1, 1.2) } else { bright(rgb(0.5, 0.42, 0.3), 1.0) }, Tex::Cracks, Blend::Glow,
                Part::new(4.2, radius * 2.4).fades(0.0, 1.0).own(0.9), None);
            p.burst(at, 12, &Spray { spread: radius * 0.6, ..smoke(with_alpha(if fel { bright(c2, 0.6) } else { rgb(0.4, 0.37, 0.33) }, 0.55)) });
        }
        "vortex" => {
            p.part(Shape::Ground, Transform::from_translation(floor), bright(c1, 1.2), Tex::Spiral, Blend::Glow,
                Part::new(secs, radius * 2.2).fades(0.4, 0.8).spin(Vec3::new(0.0, -3.0, 0.0)).own(1.0), None);
            p.part(Shape::Ground, Transform::from_translation(floor + Vec3::Y * 0.02), with_alpha(rgb(0.05, 0.0, 0.1), 0.7), Tex::Glow, Blend::Solid,
                Part::new(secs, radius * 1.4).fades(0.4, 0.8).own(0.7), None);
            p.commands.spawn((Rain { center: at, radius, rate: 40.0, acc: 0.0, kind: RainKind::Inward, c1, c2 }, Part::new(secs, 1.0), Transform::from_translation(at)));
        }
        "moon_pillar" => {
            p.part(Shape::Cylinder, Transform::from_translation(at + Vec3::Y * 15.0), bright(c1, 1.2), Tex::None, Blend::Glow,
                Part::new(1.6, 1.0).sized(Vec3::new(radius * 1.6, 30.0, radius * 1.6), Vec3::new(radius * 2.0, 30.0, radius * 2.0)).fades(0.1, 1.0).own(0.16).bare(), None);
            p.part(Shape::Cylinder, Transform::from_translation(at + Vec3::Y * 15.0), WHITE, Tex::None, Blend::Glow,
                Part::new(1.2, 1.0).sized(Vec3::new(radius * 0.6, 30.0, radius * 0.6), Vec3::new(radius * 0.2, 30.0, radius * 0.2)).fades(0.05, 0.8).own(0.3).bare(), None);
            p.part(Shape::Ground, Transform::from_translation(at + Vec3::Y * 0.12), bright(c1, 1.2), Tex::RuneCircle, Blend::Glow,
                Part::new(1.8, radius * 2.2).fades(0.1, 0.8).spin(Vec3::new(0.0, 0.6, 0.0)).own(0.9), None);
            shockwave(p, at, radius, c1, 0.6);
            p.burst(at + Vec3::Y * 0.5, 20, &Spray { spread: radius, ..motes(c1) });
        }
        _ => shockwave(p, at, radius, c1, 0.6),
    }
}

fn flower(p: &mut Painter, at: Vec3, c1: LinearRgba, c2: LinearRgba, life: f32) {
    let holder = p.holder(Transform::from_translation(at + Vec3::Y * 0.05), Part::new(life, 1.0).fades(0.5, 0.8), None);
    p.commands.entity(holder).insert(Pop(0.6));
    for k in 0..5 {
        let ang = k as f32 / 5.0 * TAU;
        let petal = Transform::from_translation(Vec3::new(ang.cos(), 0.0, ang.sin()) * 0.22)
            .with_rotation(Quat::from_rotation_y(-ang) * Quat::from_rotation_z(0.5));
        p.part(Shape::Ground, petal, bright(c1, 1.2), Tex::Petal, Blend::Glow, Part::forever(0.5), Some(holder));
    }
    p.sprite(Vec3::Y * 0.1, Tex::Glow, c2, Part::forever(0.5), Some(holder));
}

fn hand(p: &mut Painter, at: Vec3, color: LinearRgba, glow: bool, life: f32) {
    let blend = if glow { Blend::Glow } else { Blend::Solid };
    let turn = p.rng.range(0.0, TAU);
    let hand = p.holder(Transform::from_translation(at).with_rotation(Quat::from_rotation_y(turn)), Part::new(life, 1.0).fades(0.0, 0.5), None);
    p.commands.entity(hand).insert(Pop(0.3));
    mesh_bit(p, hand, Shape::Sphere, Transform::from_xyz(0.0, 0.3, 0.0), Vec3::new(0.7, 0.5, 0.5), with_alpha(color, 1.0), blend);
    for f in 0..4 {
        let x = (f as f32 - 1.5) * 0.17;
        let curl = Quat::from_rotation_x(-0.5 - f as f32 * 0.05) * Quat::from_rotation_z(x * 0.8);
        mesh_bit(p, hand, Shape::Cone, Transform::from_xyz(x, 0.95, 0.12).with_rotation(curl), Vec3::new(0.13, 0.9, 0.13), with_alpha(color, 1.0), blend);
    }
    mesh_bit(p, hand, Shape::Cone, Transform::from_xyz(0.32, 0.6, 0.05).with_rotation(Quat::from_rotation_z(-0.9)), Vec3::new(0.12, 0.6, 0.12), with_alpha(color, 1.0), blend);
}

// ---------------------------------------------------------------------------
// Landings: what a falling or flying thing does where it lands
// ---------------------------------------------------------------------------

pub(super) fn land(p: &mut Painter, name: &str, at: Vec3, c1: LinearRgba, c2: LinearRgba, radius: f32) {
    match name {
        "hammer" | "comet" | "meteor" => {
            flash(p, at + Vec3::Y * 0.8, radius * 0.9, c1);
            shockwave(p, at, radius, c1, 0.6);
            shockwave(p, at, radius * 0.6, c2, 0.45);
            p.burst(at + Vec3::Y * 0.4, (radius * 4.0) as u32 + 10, &Spray { spread: radius * 0.3, outward: true, speed: (4.0, 11.0), gravity: 7.0, ..sparks(c1, c2) });
            if name != "hammer" {
                p.burst(at, (radius * 1.5) as u32 + 4, &smoke(with_alpha(rgb(0.12, 0.1, 0.1), 0.7)));
            }
            let turn = p.rng.range(0.0, TAU);
            p.part(Shape::Ground, Transform::from_translation(at + Vec3::Y * 0.1).with_rotation(Quat::from_rotation_y(turn)), bright(c1, 1.2), Tex::Cracks, Blend::Glow,
                Part::new(2.0, radius * 2.0).fades(0.0, 1.2).own(0.9), None);
        }
        "arrow" => {
            p.burst(at + Vec3::Y * 0.2, 5, &Spray { speed: (1.0, 3.0), gravity: 6.0, life: (0.2, 0.4), ..sparks(c1, c2) });
        }
        "star" => {
            flash(p, at + Vec3::Y * 0.4, radius * 1.4, c1);
            p.burst(at + Vec3::Y * 0.3, 8, &Spray { speed: (2.0, 5.0), gravity: 5.0, ..sparks(c1, c2) });
        }
        "smoke" => {
            p.burst(at + Vec3::Y * 0.6, 22, &Spray { spread: radius * 0.5, size: (1.5, 2.6), life: (1.5, 2.5), speed: (1.0, 4.0), grow: 1.8, ..smoke(with_alpha(rgb(0.07, 0.03, 0.1), 0.85)) });
            p.burst(at + Vec3::Y * 0.6, 20, &Spray { spread: radius * 0.5, speed: (2.0, 6.0), ..sparks(c1, c2) });
            shockwave(p, at, radius, c1, 0.5);
        }
        "feathers" => {
            p.burst(at, 14, &Spray { tex: Tex::Feather, size: (0.3, 0.5), speed: (2.0, 5.0), gravity: 1.5, life: (0.8, 1.4), color2: c2, ..Spray::glow(c1) });
            flash(p, at, 1.8, c1);
        }
        _ => flash(p, at, radius, c1),
    }
}

// ---------------------------------------------------------------------------
// Lines: ahead of the caster
// ---------------------------------------------------------------------------

pub(super) fn line(p: &mut Painter, name: &str, pos: Vec3, facing: Vec3, length: f32, c1: LinearRgba, c2: LinearRgba) {
    let length = if length > 0.0 { length } else { 20.0 };
    match name {
        "fissure" => {
            // A molten crack races forward, spitting rock and fire.
            let steps = (length / 1.6) as u32;
            for i in 0..steps {
                let at = pos + facing * (1.5 + i as f32 * 1.6);
                let delay = i as f32 * 0.035;
                p.commands.spawn((Timed { at: delay, what: Later::Crack { c1, c2, facing }, pos: at }, Part::new(delay + 0.1, 1.0), Transform::default()));
            }
        }
        "stampede" => {
            // A herd of spirit beasts thunders forward.
            let side = facing.cross(Vec3::Y).normalize_or(Vec3::X);
            for i in 0..7 {
                let lane = (i as f32 - 3.0) * 1.1 + p.rng.signed() * 0.3;
                let from = pos - facing * 2.0 + side * lane + Vec3::Y * 0.9;
                let to = pos + facing * length + side * lane * 1.3 + Vec3::Y * 0.9;
                let beast = p.holder(Transform::from_translation(from).with_rotation(Quat::from_rotation_arc(Vec3::NEG_Z, facing)), Part::new(3.0, 1.0).fades(0.1, 0.3), None);
                spirit_beast(p, beast, c1, c2, if i % 2 == 0 { 1.0 } else { 0.8 });
                p.commands.entity(beast).insert(Flight { from, to: Anchor::Point(to), speed: 20.0 + p.rng.next() * 4.0, arc: 0.0, t: -p.rng.next() * 0.3, dur: 0.0, align: false, arrive: None });
                p.emitter(Transform::from_xyz(0.0, -0.8, 0.0), 18.0, Spray { tex: Tex::Glow, size: (0.4, 0.6), life: (1.0, 1.6), speed: (0.0, 0.1), grow: 0.0, ..Spray::glow(c1) }, 1.2, Some(beast));
            }
            p.burst(pos + facing * 2.0, 16, &smoke(with_alpha(rgb(0.4, 0.35, 0.25), 0.5)));
        }
        _ => {}
    }
}

/// A spectral beast: body, head, ears and legs, all glowing.
fn spirit_beast(p: &mut Painter, holder: Entity, c1: LinearRgba, c2: LinearRgba, size: f32) {
    let k = size;
    let body = with_alpha(bright(c1, 0.9), 1.0);
    mesh_bit(p, holder, Shape::Sphere, Transform::default(), Vec3::new(0.9 * k, 0.8 * k, 1.9 * k), body, Blend::Glow);
    mesh_bit(p, holder, Shape::Sphere, Transform::from_xyz(0.0, 0.35 * k, -1.05 * k), Vec3::new(0.6 * k, 0.55 * k, 0.8 * k), bright(c1, 1.2), Blend::Glow);
    mesh_bit(p, holder, Shape::Cone, Transform::from_xyz(-0.2 * k, 0.75 * k, -0.95 * k), Vec3::new(0.15 * k, 0.35 * k, 0.15 * k), bright(c2, 1.2), Blend::Glow);
    mesh_bit(p, holder, Shape::Cone, Transform::from_xyz(0.2 * k, 0.75 * k, -0.95 * k), Vec3::new(0.15 * k, 0.35 * k, 0.15 * k), bright(c2, 1.2), Blend::Glow);
    for (i, (x, z)) in [(-0.3, -0.6), (0.3, -0.6), (-0.3, 0.6), (0.3, 0.6)].into_iter().enumerate() {
        let leg = p.holder(Transform::from_xyz(x * k, -0.25 * k, z * k), Part::forever(1.0).spin(Vec3::ZERO), Some(holder));
        p.commands.entity(leg).insert(Gallop(if i % 3 == 0 { 0.0 } else { PI }));
        mesh_bit(p, leg, Shape::Cylinder, Transform::from_xyz(0.0, -0.35 * k, 0.0), Vec3::new(0.16 * k, 0.7 * k, 0.16 * k), body, Blend::Glow);
    }
    p.sprite(Vec3::ZERO, Tex::Glow, c2, Part::forever(2.6 * k).own(0.35), Some(holder));
}

/// Swings a leg back and forth.
#[derive(Component)]
pub(super) struct Gallop(pub(super) f32);

fn beast_head(p: &mut Painter, holder: Entity, c1: LinearRgba, k: f32) {
    mesh_bit(p, holder, Shape::Sphere, Transform::default(), Vec3::new(0.9 * k, 0.8 * k, 1.0 * k), bright(c1, 1.1), Blend::Glow);
    mesh_bit(p, holder, Shape::Sphere, Transform::from_xyz(0.0, -0.1 * k, -0.6 * k), Vec3::new(0.45 * k, 0.4 * k, 0.8 * k), bright(c1, 1.2), Blend::Glow);
    for x in [-0.28, 0.28] {
        mesh_bit(p, holder, Shape::Cone, Transform::from_xyz(x * k, 0.55 * k, 0.1 * k), Vec3::new(0.2 * k, 0.5 * k, 0.2 * k), bright(c1, 1.3), Blend::Glow);
    }
    p.sprite(Vec3::ZERO, Tex::Glow, c1, Part::forever(2.5 * k).own(0.4), Some(holder));
}

fn falcon(p: &mut Painter, holder: Entity, c1: LinearRgba, c2: LinearRgba) {
    // Flies along +Y (it is aligned to its flight).
    mesh_bit(p, holder, Shape::Sphere, Transform::default(), Vec3::new(0.45, 1.1, 0.4), bright(c1, 1.2), Blend::Glow);
    mesh_bit(p, holder, Shape::Cone, Transform::from_xyz(0.0, 0.7, 0.0), Vec3::new(0.18, 0.35, 0.18), bright(c2, 1.4), Blend::Glow);
    for side in [-1.0f32, 1.0] {
        let wing = p.holder(Transform::from_xyz(side * 0.25, 0.1, 0.0), Part::forever(1.0), Some(holder));
        p.commands.entity(wing).insert(Flap(side));
        p.part(Shape::Ground, Transform::from_xyz(side * 0.8, 0.0, 0.0).with_rotation(Quat::from_rotation_y(side * 0.3)), bright(c1, 1.2), Tex::Feather, Blend::Glow,
            Part::forever(1.0).sized(Vec3::new(1.6, 1.0, 0.7), Vec3::new(1.6, 1.0, 0.7)), Some(wing));
    }
    p.emitter(Transform::default(), 30.0, Spray { tex: Tex::Feather, size: (0.2, 0.35), life: (0.4, 0.8), gravity: 1.0, ..Spray::glow(c1) }, f32::INFINITY, Some(holder));
}

/// Flaps a wing (side -1 or 1).
#[derive(Component)]
pub(super) struct Flap(pub(super) f32);

// ---------------------------------------------------------------------------
// Dashes: jumps, teleports and charges
// ---------------------------------------------------------------------------

pub(super) fn dash_start(p: &mut Painter, name: &str, start: Vec3, c1: LinearRgba, c2: LinearRgba) {
    match name {
        "smoke" => p.burst(start + Vec3::Y * 1.0, 14, &smoke(with_alpha(bright(c2, 1.0), 0.8))),
        "portal" => portal(p, start, c1, c2),
        _ => {}
    }
}

pub(super) fn dash_end(p: &mut Painter, name: &str, start: Vec3, end: Vec3, unit: Entity, c1: LinearRgba, c2: LinearRgba) {
    match name {
        "leap" => {
            // An ember trail along the arc of the jump.
            let n = 18;
            let high = start.distance(end) * 0.25 + 2.0;
            for i in 0..=n {
                let t = i as f32 / n as f32;
                let at = start.lerp(end, t) + Vec3::Y * ((t * PI).sin() * high + 1.0);
                p.sprite(at, Tex::Glow, bright(c1, 1.4), Part::new(0.6 + t * 0.4, 0.8).grow(0.2).vel(Vec3::Y * 0.6), None);
            }
        }
        "streak" | "claw" => {
            p.strip(Anchor::Point(start + Vec3::Y * 1.0), Anchor::Point(end + Vec3::Y * 1.0), 1.4, bright(c1, 1.6), Tex::Streak, Part::new(0.6, 1.0).fades(0.0, 0.5).own(1.0));
            // A glowing trail left on the ground.
            let n = (start.distance(end) / 1.2) as u32;
            for i in 0..n {
                let at = start.lerp(end, i as f32 / n.max(1) as f32) + Vec3::Y * 0.1;
                p.part(Shape::Ground, Transform::from_translation(at), c1, Tex::Glow, Blend::Glow, Part::new(1.6, 1.4).fades(0.0, 1.0), None);
            }
            if name == "claw" {
                let side = (end - start).cross(Vec3::Y).normalize_or(Vec3::X);
                for k in -1..=1 {
                    let off = side * k as f32 * 0.35 + Vec3::Y * 1.1;
                    let dir = (end - start).normalize_or(Vec3::NEG_Z);
                    p.strip(Anchor::Point(end + off - dir * 1.2 + Vec3::Y * 0.6), Anchor::Point(end + off + dir * 0.2 - Vec3::Y * 0.6), 0.25, bright(c1, 2.0), Tex::Streak,
                        Part::new(0.4, 1.0).fades(0.0, 0.3).own(1.0));
                }
            }
            p.emitter(Transform::from_xyz(0.0, 1.0, 0.0), 40.0, Spray { size: (0.3, 0.5), life: (0.3, 0.6), color2: c2, ..Spray::glow(c1) }, 0.4, Some(unit));
        }
        "smoke" => {
            p.burst(end + Vec3::Y * 1.0, 14, &smoke(with_alpha(bright(c2, 1.0), 0.8)));
            p.burst(end + Vec3::Y * 1.0, 10, &sparks(c1, c1));
        }
        "portal" => portal(p, end, c1, c2),
        _ => {}
    }
}

fn portal(p: &mut Painter, at: Vec3, c1: LinearRgba, c2: LinearRgba) {
    let holder = p.holder(Transform::from_translation(at + Vec3::Y * 1.3), Part::new(1.4, 1.0).fades(0.0, 0.6), None);
    p.commands.entity(holder).insert(Pop(0.25));
    for (i, size) in [2.6f32, 1.9].into_iter().enumerate() {
        let ring = p.part(Shape::Quad, Transform::default(), bright(if i == 0 { c1 } else { c2 }, 1.6), Tex::Ring, Blend::Glow,
            Part::forever(size).spin(Vec3::new(0.0, 0.0, if i == 0 { 4.0 } else { -6.0 })), Some(holder));
        let _ = ring;
    }
    p.sprite(Vec3::ZERO, Tex::RuneFel, bright(c1, 1.0), Part::forever(2.2).spin(Vec3::new(0.0, 0.0, 2.0)).own(0.7), Some(holder));
    p.burst(at + Vec3::Y * 1.3, 14, &sparks(c1, c2));
}

// ---------------------------------------------------------------------------
// Beams: caster to target
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
pub(super) fn beam(p: &mut Painter, name: &str, caster: Entity, target: Entity, chest: f32, secs: f32, c1: LinearRgba, c2: LinearRgba) -> Vec<Entity> {
    let secs = if secs > 0.0 { secs } else { 1.0 };
    let a = Anchor::Unit(caster, 1.3);
    let b = Anchor::Unit(target, chest.max(0.8));
    match name {
        "light" => {
            let core = p.strip(a, b, 0.5, WHITE, Tex::Streak, Part::new(secs, 1.0).fades(0.15, 0.3).own(1.0));
            let glow = p.strip(a, b, 1.6, bright(c1, 1.2), Tex::Streak, Part::new(secs, 1.0).fades(0.15, 0.3).flicker(0.15).own(0.8));
            let motes = p.emitter(Transform::default(), 30.0, Spray { spread: 0.6, ..motes(c1) }, secs, None);
            p.commands.entity(motes).insert(Follow { unit: target, offset: Vec3::Y * chest });
            vec![core, glow, motes]
        }
        "tendril" => {
            let e = p.strip(a, b, 0.5, bright(c1, 1.5), Tex::Streak, Part::new(secs, 1.0).fades(0.0, secs * 0.6).own(1.0));
            p.commands.entity(e).insert(Strip { a, b, width: 0.5, wave: 0.6, segment: None });
            vec![e]
        }
        "lightning" => {
            let mut parts = Vec::new();
            for _ in 0..2 {
                zap(p, a, b, c1, secs);
            }
            let glow = p.strip(a, b, 1.0, bright(c2, 1.0), Tex::Streak, Part::new(secs, 1.0).fades(0.0, secs * 0.5).own(0.6));
            parts.push(glow);
            parts
        }
        "chains" | "fel_chains" => {
            let chain = p.holder(Transform::default(), Part::new(secs, 1.0).own(1.0), None);
            p.commands.entity(chain).insert(Links { a, b, spacing: 0.5, size: 0.42 });
            for i in 0..60 {
                let link = p.part(Shape::Torus, Transform::default(), bright(c1, 1.3), Tex::None, Blend::Glow, Part::forever(0.4).fades(0.0, 0.0), Some(chain));
                p.commands.entity(link).insert((Link(i), Visibility::Hidden));
            }
            let glow = p.strip(a, b, 0.9, with_alpha(c1, 1.0), Tex::Streak, Part::new(secs, 1.0).fades(0.2, 0.5).flicker(0.2).own(0.35));
            let mut parts = vec![chain, glow];
            if name == "fel_chains" {
                // Wisps of health flow back along the chain to the caster.
                let wisps = p.commands.spawn((WispFlow { from: target, to: caster, every: 0.35, acc: 0.0 }, Part::new(secs, 1.0), Transform::default())).id();
                parts.push(wisps);
            }
            parts
        }
        _ => Vec::new(),
    }
}

/// Sends wisps from one unit to another every so often (Soul Chains' drain).
#[derive(Component)]
pub(super) struct WispFlow {
    pub(super) from: Entity,
    pub(super) to: Entity,
    pub(super) every: f32,
    pub(super) acc: f32,
}

// ---------------------------------------------------------------------------
// Traps and summons
// ---------------------------------------------------------------------------

pub(super) fn trap_burst(p: &mut Painter, name: &str, at: Vec3, c1: LinearRgba, c2: LinearRgba) {
    match name {
        "trap_rune" => {
            // The rune bursts upward in a spiral of wind.
            for i in 0..24 {
                let ang = i as f32 / 24.0 * TAU * 2.0;
                let dir = Vec3::new(ang.cos(), 0.0, ang.sin());
                p.sprite(at + dir * 0.8 + Vec3::Y * 0.3, Tex::Glow, bright(c1, 1.4), Part::new(0.8, 0.6).grow(0.3).vel(Vec3::Y * 7.0 + dir.cross(Vec3::Y) * 4.0).drag(1.0), None);
            }
            shockwave(p, at, 5.0, c1, 0.5);
            flash(p, at + Vec3::Y * 0.6, 2.5, c2);
        }
        _ => {
            flash(p, at + Vec3::Y * 0.8, 6.0, c1);
            shockwave(p, at, 8.0, c1, 0.55);
            p.burst(at + Vec3::Y * 0.6, 30, &Spray { outward: true, spread: 2.0, speed: (5.0, 10.0), ..sparks(c1, c2) });
        }
    }
}

pub(super) fn summon_flash(p: &mut Painter, name: &str, at: Vec3, c1: LinearRgba, c2: LinearRgba) {
    if name == "grove_guardian" {
        p.burst(at + Vec3::Y * 1.0, 30, &Spray { tex: Tex::Leaf, spread: 1.5, speed: (1.0, 4.0), lift: Vec3::Y * 2.0, life: (0.8, 1.6), color2: c2, ..Spray::glow(c1) });
    } else {
        p.burst(at + Vec3::Y * 1.0, 16, &smoke(with_alpha(bright(c2, 1.0), 0.85)));
    }
    flash(p, at + Vec3::Y * 1.0, 3.0, c1);
}

// ---------------------------------------------------------------------------
// Auras: on a unit for as long as it carries the spell
// ---------------------------------------------------------------------------

pub(super) fn aura(p: &mut Painter, name: &str, root: Entity, unit: Entity, height: f32, c1: LinearRgba, c2: LinearRgba) {
    let chest = height * 0.6;
    let _ = unit;
    match name {
        "flames" | "titan" => {
            let (c, size, rate) = if name == "flames" { (rgb(1.0, 0.12, 0.05), (0.5, 0.9), 26.0) } else { (rgb(1.0, 0.45, 0.1), (0.2, 0.35), 18.0) };
            p.emitter(Transform::from_xyz(0.0, height * 0.1, 0.0), rate,
                Spray { spread: 0.5, height: (0.0, height * 0.8), size, life: (0.5, 0.9), lift: Vec3::Y * 2.2, speed: (0.0, 0.3), grow: -0.3, color2: c1, ..Spray::glow(bright(c, 1.4)) },
                f32::INFINITY, Some(root));
            p.sprite(Vec3::Y * chest, Tex::Glow, if name == "titan" { bright(c1, 0.9) } else { c }, Part::forever(height * 1.3).flicker(0.25).own(0.45), Some(root));
        }
        "plates" | "prism" => {
            // Translucent panes with bright rims, standing around the unit and circling it.
            let (tex, size, count) = if name == "plates" { (Tex::Plate, Vec3::new(0.75, 1.0, 1.0), 4) } else { (Tex::RuneHex, Vec3::new(0.85, 1.0, 0.85), 6) };
            for i in 0..count {
                let holder = p.holder(Transform::default(), Part::forever(1.0), Some(root));
                p.commands.entity(holder).insert(Orbit { radius: 1.05, speed: if name == "plates" { 0.3 } else { -0.22 }, height: chest, phase: i as f32 / count as f32 * TAU, bob: 0.12, face: true });
                // The ground mesh stood up on its edge, facing out from the unit.
                let stand = Transform::from_rotation(Quat::from_rotation_x(PI / 2.0));
                p.part(Shape::Ground, stand, bright(c1, 1.0), tex, Blend::Glow, Part::forever(1.0).sized(size, size).own(0.9), Some(holder));
            }
            p.sprite(Vec3::Y * chest, Tex::Glow, c1, Part::forever(height * 1.1).own(0.18), Some(root));
        }
        "halo" | "bubble" => {
            let ring = p.part(Shape::Torus, Transform::from_xyz(0.0, height + 0.35, 0.0), bright(c1, 1.6), Tex::None, Blend::Glow,
                Part::forever(1.0).sized(Vec3::new(0.45, 0.6, 0.45), Vec3::new(0.45, 0.6, 0.45)).spin(Vec3::new(0.0, 1.0, 0.0)), Some(root));
            if name == "bubble" {
                p.commands.entity(ring).despawn();
                for i in 0..6 {
                    let feather = p.sprite(Vec3::ZERO, Tex::Feather, bright(c1, 1.1), Part::forever(0.5), Some(root));
                    p.commands.entity(feather).insert(Orbit { radius: 1.1, speed: 0.25, height: chest, phase: i as f32 / 6.0 * TAU, bob: 0.4, face: false });
                }
            }
            p.part(Shape::Sphere, Transform::from_xyz(0.0, chest, 0.0), c1, Tex::None, Blend::Glow, Part::forever(height * 1.25).own(if name == "bubble" { 0.2 } else { 0.12 }), Some(root));
        }
        "wings" | "ascend" => {
            let span = if name == "wings" { 1.0 } else { 0.7 };
            for side in [-1.0f32, 1.0] {
                let wing = p.holder(Transform::from_xyz(side * 0.25, chest + 0.2, 0.3), Part::forever(1.0), Some(root));
                p.commands.entity(wing).insert(Flap(side * 0.35));
                for f in 0..7 {
                    let a = side * (0.3 + f as f32 * 0.17);
                    let len = (1.8 - (f as f32 - 2.0).abs() * 0.15) * span * height * 0.55;
                    let feather = Transform::from_translation(Vec3::new(a.sin() * len * 0.5, a.cos().abs() * len * 0.35, 0.0))
                        .with_rotation(Quat::from_rotation_z(-a) * Quat::from_rotation_x(PI / 2.0));
                    p.part(Shape::Ground, feather, bright(c1, 1.3), Tex::Feather, Blend::Glow,
                        Part::forever(1.0).sized(Vec3::new(len * 0.35, 1.0, len), Vec3::new(len * 0.35, 1.0, len)).own(0.85), Some(wing));
                }
            }
            p.emitter(Transform::from_xyz(0.0, chest + 0.5, 0.4), 6.0,
                Spray { tex: Tex::Feather, spread: 1.4, size: (0.25, 0.4), life: (1.2, 2.0), gravity: 0.6, speed: (0.0, 0.3), color2: c2, ..Spray::glow(c1) }, f32::INFINITY, Some(root));
            p.sprite(Vec3::Y * chest, Tex::Glow, c1, Part::forever(height * 1.3).own(0.35), Some(root));
        }
        "nets" => {
            p.part(Shape::Ground, Transform::from_xyz(0.0, 0.1, 0.0), bright(c1, 1.2), Tex::RuneSpiral, Blend::Glow, Part::forever(2.2).spin(Vec3::new(0.0, 0.8, 0.0)).own(0.9), Some(root));
            for i in 0..5 {
                let ang = i as f32 / 5.0 * TAU;
                let strand = Transform::from_translation(Vec3::new(ang.cos() * 0.5, 0.5, ang.sin() * 0.5)).with_rotation(Quat::from_rotation_z(ang.cos() * 0.3) * Quat::from_rotation_x(ang.sin() * 0.3));
                p.part(Shape::Cylinder, strand, bright(c1, 1.0), Tex::None, Blend::Glow, Part::forever(1.0).sized(Vec3::new(0.07, 1.0, 0.07), Vec3::new(0.07, 1.0, 0.07)).own(0.8), Some(root));
            }
        }
        "mist" | "poison" | "shadow_twin" => {
            let (c, rate) = match name {
                "mist" => (with_alpha(c1.mix_toward(c2, 0.4), 0.3), 4.0),
                "poison" => (with_alpha(rgb(0.45, 0.1, 0.6), 0.25), 3.0),
                _ => (with_alpha(c2, 0.6), 10.0),
            };
            if name == "poison" {
                // Dark-purple drips from the hands.
                p.emitter(Transform::from_xyz(0.0, chest * 0.85, 0.0), 26.0,
                    Spray { spread: 0.5, size: (0.2, 0.32), life: (0.5, 0.8), gravity: 9.0, speed: (0.0, 0.2), grow: 0.0, ..Spray::glow(bright(rgb(0.7, 0.2, 1.0), 1.6)) },
                    f32::INFINITY, Some(root));
                for side in [-0.45f32, 0.45] {
                    p.sprite(Vec3::new(side, chest * 0.85, 0.2), Tex::Glow, bright(rgb(0.6, 0.15, 0.9), 1.4), Part::forever(0.7).flicker(0.4).own(0.9), Some(root));
                }
            }
            p.emitter(Transform::from_xyz(0.0, 0.3, 0.0), rate,
                Spray { spread: 0.6, height: (0.0, height * 0.7), size: (0.6, 1.1), life: (0.9, 1.5), speed: (0.1, 0.5), lift: Vec3::Y * 0.4, ..smoke(c) },
                f32::INFINITY, Some(root));
            if name == "shadow_twin" {
                p.sprite(Vec3::Y * chest, Tex::Glow, bright(c1, 0.8), Part::forever(height * 1.2).own(0.4), Some(root));
            }
        }
        "afterimages" => {
            p.emitter(Transform::from_xyz(0.0, chest, 0.0), 22.0,
                Spray { spread: 0.3, height: (-chest * 0.6, chest * 0.6), size: (0.6, 1.0), life: (0.25, 0.45), speed: (0.0, 0.1), grow: -0.2, color2: c2, ..Spray::glow(bright(c1, 0.9)) },
                f32::INFINITY, Some(root));
        }
        "shackles" => {
            for i in 0..3 {
                let ring = p.part(Shape::Torus, Transform::from_rotation(Quat::from_rotation_z(0.3 * (i as f32 - 1.0))), bright(c1, 1.5), Tex::None, Blend::Glow,
                    Part::forever(1.0).sized(Vec3::new(0.75, 1.4, 0.75), Vec3::new(0.75, 1.4, 0.75)).spin(Vec3::new(0.0, 2.0 + i as f32, 0.0)), Some(root));
                p.commands.entity(ring).insert(Orbit { radius: 0.0, speed: 0.0, height: height - 0.05 - i as f32 * 0.25, phase: 0.0, bob: 0.1, face: false });
            }
            p.sprite(Vec3::Y * (height - 0.2), Tex::Glow, c1, Part::forever(1.8).flicker(0.3).own(0.5), Some(root));
        }
        "static" | "elemental" => {
            p.part(Shape::Sphere, Transform::from_xyz(0.0, chest, 0.0), bright(c1, 1.0), Tex::None, Blend::Glow,
                Part::forever(if name == "static" { 4.4 } else { height * 1.1 }).flicker(0.4).own(0.16), Some(root));
            p.commands.spawn((Crackle { unit, radius: if name == "static" { 2.2 } else { 1.0 }, height: chest, every: 0.12, acc: 0.0, c: c1 }, Part::forever(1.0), Transform::default(), ChildOf(root)));
            if name == "elemental" {
                p.emitter(Transform::from_xyz(0.0, 0.2, 0.0), 20.0, Spray { spread: 0.7, height: (0.0, height), size: (0.2, 0.35), life: (0.6, 1.0), lift: Vec3::Y * 1.2, ..Spray::glow(c2) }, f32::INFINITY, Some(root));
            }
        }
        "water_rings" => {
            for i in 0..3 {
                let ring = p.part(Shape::Torus, Transform::default(), bright(c1, 1.2), Tex::None, Blend::Glow,
                    Part::forever(1.0).sized(Vec3::new(0.7, 0.5, 0.7), Vec3::new(0.7, 0.5, 0.7)).own(0.7), Some(root));
                p.commands.entity(ring).insert(Orbit { radius: 0.12, speed: 1.2 + i as f32 * 0.3, height: 0.2 + i as f32 * 0.35, phase: i as f32 * 2.0, bob: 0.08, face: false });
            }
            p.emitter(Transform::from_xyz(0.0, 0.4, 0.0), 12.0, Spray { spread: 0.7, size: (0.12, 0.2), life: (0.4, 0.7), speed: (0.5, 1.5), gravity: 6.0, ..Spray::glow(c2) }, f32::INFINITY, Some(root));
        }
        "rune_rings" => {
            for (i, (tilt, size)) in [(0.0f32, 3.2f32), (PI / 2.0, 2.6), (PI / 3.0, 2.2)].into_iter().enumerate() {
                let holder = p.holder(Transform::from_xyz(0.0, chest, 0.0).with_rotation(Quat::from_rotation_x(tilt)), Part::forever(1.0).spin(Vec3::new(0.0, 1.5 + i as f32, 0.0)), Some(root));
                p.part(Shape::Ground, Transform::default(), bright(if i == 1 { c2 } else { c1 }, 1.3), if i == 0 { Tex::RuneHex } else { Tex::RuneCircle }, Blend::Glow, Part::forever(size).own(0.9), Some(holder));
            }
        }
        "hex_rune" | "trap_rune" | "geo_rune" => {
            let tex = match name {
                "hex_rune" => Tex::RuneFel,
                "trap_rune" => Tex::RuneSpiral,
                _ => Tex::RuneHex,
            };
            p.part(Shape::Ground, Transform::from_xyz(0.0, 0.12, 0.0), bright(c1, 1.3), tex, Blend::Glow,
                Part::forever(if name == "hex_rune" { 2.6 } else { 2.2 }).spin(Vec3::new(0.0, if name == "geo_rune" { 0.6 } else { -1.0 }, 0.0)).flicker(0.15).own(0.9), Some(root));
            p.emitter(Transform::from_xyz(0.0, 0.1, 0.0), 5.0, Spray { spread: 0.9, ..motes(c2) }, f32::INFINITY, Some(root));
        }
        "skull_crown" => {
            for i in 0..5 {
                let skull = p.sprite(Vec3::ZERO, Tex::Skull, bright(c1, 1.3), Part::forever(0.45).flicker(0.2), Some(root));
                p.commands.entity(skull).insert(Orbit { radius: 0.55, speed: 0.4, height: height + 0.35, phase: i as f32 / 5.0 * TAU, bob: 0.06, face: false });
            }
            p.emitter(Transform::from_xyz(0.0, height + 0.3, 0.0), 10.0, Spray { spread: 0.5, size: (0.15, 0.3), lift: Vec3::Y * 0.8, ..Spray::glow(c1) }, f32::INFINITY, Some(root));
        }
        "flowers" => {
            for i in 0..7 {
                let ang = i as f32 / 7.0 * TAU;
                let holder = p.holder(Transform::from_translation(Vec3::new(ang.cos(), 0.08, ang.sin()) * 0.9), Part::forever(1.0), Some(root));
                p.commands.entity(holder).insert(Pop(0.8));
                for k in 0..5 {
                    let a = k as f32 / 5.0 * TAU;
                    let petal = Transform::from_translation(Vec3::new(a.cos(), 0.0, a.sin()) * 0.18).with_rotation(Quat::from_rotation_y(-a) * Quat::from_rotation_z(0.5));
                    p.part(Shape::Ground, petal, bright(c1, 1.2), Tex::Petal, Blend::Glow, Part::forever(0.42), Some(holder));
                }
                p.sprite(Vec3::Y * 0.1, Tex::Glow, c2, Part::forever(0.4), Some(holder));
            }
            p.emitter(Transform::from_xyz(0.0, 0.2, 0.0), 4.0, Spray { tex: Tex::Petal, spread: 0.9, size: (0.2, 0.3), life: (1.0, 1.8), lift: Vec3::Y * 0.8, ..Spray::glow(c1) }, f32::INFINITY, Some(root));
        }
        "grove_guardian" => {
            p.emitter(Transform::from_xyz(0.0, 1.0, 0.0), 10.0,
                Spray { tex: Tex::Leaf, spread: 1.5, height: (0.0, height), size: (0.25, 0.4), life: (1.0, 1.8), speed: (0.3, 1.0), gravity: 0.5, color2: c2, ..Spray::glow(c1) },
                f32::INFINITY, Some(root));
        }
        _ => {
            p.sprite(Vec3::Y * chest, Tex::Glow, c1, Part::forever(height).own(0.4), Some(root));
        }
    }
}

/// Throws short sparks of lightning around a unit (Static Field, Avatar of the Elements).
#[derive(Component)]
pub(super) struct Crackle {
    pub(super) unit: Entity,
    pub(super) radius: f32,
    pub(super) height: f32,
    pub(super) every: f32,
    pub(super) acc: f32,
    pub(super) c: LinearRgba,
}

trait MixToward {
    fn mix_toward(self, other: LinearRgba, t: f32) -> LinearRgba;
}

impl MixToward for LinearRgba {
    fn mix_toward(self, other: LinearRgba, t: f32) -> LinearRgba {
        LinearRgba::new(
            self.red + (other.red - self.red) * t,
            self.green + (other.green - self.green) * t,
            self.blue + (other.blue - self.blue) * t,
            self.alpha + (other.alpha - self.alpha) * t,
        )
    }
}

// ---------------------------------------------------------------------------
// Things that keep going: rain, timed steps, crackles, wisps, wings and legs
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum RainKind {
    Arrows,
    Stars,
    Meteors,
    Bolts,
    /// Sparks pulled into the middle (a vortex).
    Inward,
}

#[derive(Component)]
pub(super) struct Rain {
    pub(super) center: Vec3,
    pub(super) radius: f32,
    pub(super) rate: f32,
    pub(super) acc: f32,
    pub(super) kind: RainKind,
    pub(super) c1: LinearRgba,
    pub(super) c2: LinearRgba,
}

/// Something to do a moment later.
#[derive(Component)]
pub(super) struct Timed {
    pub(super) at: f32,
    pub(super) what: Later,
    pub(super) pos: Vec3,
}

pub(super) enum Later {
    Ring { radius: f32, c1: LinearRgba, c2: LinearRgba },
    Crack { c1: LinearRgba, c2: LinearRgba, facing: Vec3 },
    Done,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn rain(
    mut commands: Commands,
    time: Res<Time>,
    kit: Option<Res<Kit>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut cache: ResMut<MatCache>,
    mut rng: ResMut<Rng>,
    mut rains: Query<&mut Rain>,
    mut timed: Query<(&mut Timed, &Part)>,
    mut crackles: Query<(&mut Crackle, &GlobalTransform)>,
    mut flows: Query<&mut WispFlow>,
    units: Query<&GlobalTransform>,
) {
    let Some(kit) = kit else { return };
    let dt = time.delta_secs().min(0.1);
    let mut p = Painter { commands: &mut commands, kit: &kit, mats: &mut mats, cache: &mut cache, rng: &mut rng, scale: 1.0 };
    for mut rain in &mut rains {
        rain.acc += rain.rate * dt;
        while rain.acc >= 1.0 {
            rain.acc -= 1.0;
            let at = rain.center + p.rng.disc(rain.radius);
            let (c1, c2) = (rain.c1, rain.c2);
            match rain.kind {
                RainKind::Arrows => {
                    let from = at + Vec3::new(p.rng.signed() * 2.0, 14.0, p.rng.signed() * 2.0);
                    let arrow = p.holder(Transform::from_translation(from), Part::new(2.0, 1.0), None);
                    mesh_bit(&mut p, arrow, Shape::Cylinder, Transform::default(), Vec3::new(0.05, 1.1, 0.05), bright(c1, 1.4), Blend::Glow);
                    p.sprite(Vec3::ZERO, Tex::Glow, c1, Part::forever(0.6), Some(arrow));
                    p.commands.entity(arrow).insert(Flight { from, to: Anchor::Point(at), speed: 40.0, arc: 0.0, t: 0.0, dur: 0.0, align: true, arrive: Some(Arrival::Land { name: "arrow", c1, c2, radius: 0.5 }) });
                }
                RainKind::Stars | RainKind::Meteors => {
                    let meteor = rain.kind == RainKind::Meteors;
                    let from = at + Vec3::new(p.rng.signed() * 4.0 + 5.0, 18.0, p.rng.signed() * 4.0);
                    let body = p.holder(Transform::from_translation(from), Part::new(2.0, 1.0), None);
                    if meteor {
                        orb(&mut p, body, 1.2, c1, rgb(0.15, 0.3, 0.1));
                        p.emitter(Transform::default(), 30.0, Spray { size: (0.8, 1.3), life: (0.5, 0.9), ..smoke(with_alpha(rgb(0.05, 0.05, 0.05), 0.7)) }, f32::INFINITY, Some(body));
                    } else {
                        p.sprite(Vec3::ZERO, Tex::Star, bright(c1, 1.8), Part::forever(1.3).spin(Vec3::new(0.0, 0.0, 5.0)), Some(body));
                        p.emitter(Transform::default(), 40.0, Spray { size: (0.4, 0.7), life: (0.2, 0.4), color2: c2, ..Spray::glow(c1) }, f32::INFINITY, Some(body));
                    }
                    let name = if meteor { "meteor" } else { "star" };
                    p.commands.entity(body).insert(Flight { from, to: Anchor::Point(at), speed: if meteor { 26.0 } else { 32.0 }, arc: 0.0, t: 0.0, dur: 0.0, align: false,
                        arrive: Some(Arrival::Land { name, c1, c2, radius: if meteor { 3.0 } else { 1.6 } }) });
                }
                RainKind::Bolts => {
                    let top = at + Vec3::Y * 11.0;
                    zap(&mut p, Anchor::Point(top), Anchor::Point(at), c2, 0.2);
                    zap(&mut p, Anchor::Point(top), Anchor::Point(at), c1, 0.25);
                    flash(&mut p, at + Vec3::Y * 0.3, 2.5, c1);
                    p.burst(at + Vec3::Y * 0.2, 6, &sparks(c1, c2));
                }
                RainKind::Inward => {
                    let ang = p.rng.range(0.0, TAU);
                    let from = rain.center + Vec3::new(ang.cos(), 0.0, ang.sin()) * rain.radius + Vec3::Y * p.rng.range(0.2, 1.8);
                    let to = rain.center + Vec3::Y * 0.5;
                    let swirl = Vec3::new(-ang.sin(), 0.0, ang.cos()) * 4.0;
                    p.sprite(from, Tex::Glow, bright(c1, 1.5), Part::new(0.8, 0.35).vel((to - from) * 1.2 + swirl).grow(0.3), None);
                }
            }
        }
    }
    for (mut t, part) in &mut timed {
        if part.age < t.at {
            continue;
        }
        let pos = t.pos;
        match std::mem::replace(&mut t.what, Later::Done) {
            Later::Ring { radius, c1, c2 } => {
                shockwave(&mut p, pos, radius, c1, 0.6);
                shockwave(&mut p, pos, radius * 0.6, c2, 0.5);
                flash(&mut p, pos + Vec3::Y * 1.5, 4.0, c1);
                p.burst(pos + Vec3::Y * 0.5, 24, &Spray { spread: 1.0, outward: true, speed: (4.0, 9.0), ..motes(c1) });
            }
            Later::Crack { c1, c2, facing } => {
                let yaw = Quat::from_rotation_arc(Vec3::NEG_Z, facing);
                p.part(Shape::Ground, Transform::from_translation(pos + Vec3::Y * 0.12).with_rotation(yaw), bright(c1, 1.7), Tex::Cracks, Blend::Glow,
                    Part::new(3.0, 2.6).fades(0.0, 1.5).own(1.0), None);
                for _ in 0..2 {
                    let dir = (p.rng.dir(0.0) * Vec3::new(1.0, 0.0, 1.0) + Vec3::Y * 1.5).normalize();
                    let speed = p.rng.range(5.0, 9.0);
                    let size = p.rng.range(0.25, 0.5);
                    let rock = p.holder(Transform::from_translation(pos + Vec3::Y * 0.3), Part::new(1.0, 1.0).vel(dir * speed).gravity(14.0).spin(Vec3::new(5.0, 3.0, 2.0)), None);
                    mesh_bit(&mut p, rock, Shape::Gem, Transform::default(), Vec3::splat(size), with_alpha(rgb(0.42, 0.33, 0.25), 1.0), Blend::Solid);
                }
                p.burst(pos + Vec3::Y * 0.3, 5, &Spray { speed: (1.0, 3.0), lift: Vec3::Y * 2.5, life: (0.4, 0.8), color2: c2, ..Spray::glow(bright(rgb(1.0, 0.4, 0.1), 1.6)) });
            }
            Later::Done => {}
        }
    }
    for (mut crackle, global) in &mut crackles {
        crackle.acc += dt;
        if crackle.acc < crackle.every {
            continue;
        }
        crackle.acc = 0.0;
        let center = global.translation() + Vec3::Y * crackle.height;
        let a = center + p.rng.dir(0.0) * crackle.radius * 0.3;
        let b = center + p.rng.dir(0.0) * crackle.radius;
        zap(&mut p, Anchor::Point(a), Anchor::Point(b), crackle.c, 0.12);
        let _ = crackle.unit;
    }
    for mut flow in &mut flows {
        flow.acc += dt;
        if flow.acc < flow.every {
            continue;
        }
        flow.acc = 0.0;
        let Ok(from) = units.get(flow.from) else { continue };
        let from = from.translation() + Vec3::Y * 1.2;
        let wisp = p.holder(Transform::from_translation(from), Part::new(3.0, 1.0), None);
        let c = rgb(0.4, 1.0, 0.3);
        orb(&mut p, wisp, 0.3, c, c);
        p.commands.entity(wisp).insert(Flight { from, to: Anchor::Unit(flow.to, 1.2), speed: 12.0, arc: 0.8, t: 0.0, dur: 0.0, align: false, arrive: None });
    }
}

/// Wings flap, legs gallop and falling bells stop at the ground.
pub(super) fn timed(time: Res<Time>, mut flaps: Query<(&Flap, &mut Transform), Without<Gallop>>, mut legs: Query<(&Gallop, &mut Transform), Without<Flap>>, mut stops: Query<(&StopAt, &mut Part, &Transform), (Without<Flap>, Without<Gallop>)>) {
    let t = time.elapsed_secs();
    for (flap, mut transform) in &mut flaps {
        transform.rotation = Quat::from_rotation_y(flap.0 * ((t * 5.0).sin() * 0.35 + 0.2));
    }
    for (gallop, mut transform) in &mut legs {
        transform.rotation = Quat::from_rotation_x((t * 14.0 + gallop.0).sin() * 0.7);
    }
    for (stop, mut part, transform) in &mut stops {
        if transform.translation.y <= stop.0 {
            part.vel = Vec3::ZERO;
        }
    }
}
