//! The pieces the class realm's effects are drawn from: procedural textures and meshes, glowing
//! materials in a class's colours, and the moving parts (particles, projectiles, beams, emitters,
//! orbiters) with the systems that animate them. Nothing here comes from the game's own files.

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

use bevy::asset::RenderAssetUsages;
use bevy::color::Mix;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

// ---------------------------------------------------------------------------
// Random numbers (xorshift; no dependency)
// ---------------------------------------------------------------------------

#[derive(Resource)]
pub(super) struct Rng(u64);

impl Default for Rng {
    fn default() -> Self {
        Self(0x9e37_79b9_7f4a_7c15)
    }
}

impl Rng {
    pub(super) fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }

    pub(super) fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next()
    }

    pub(super) fn signed(&mut self) -> f32 {
        self.range(-1.0, 1.0)
    }

    /// A random direction, flattened toward the ground by `flat` (0: any, 1: horizontal).
    pub(super) fn dir(&mut self, flat: f32) -> Vec3 {
        let a = self.range(0.0, TAU);
        let y = self.signed() * (1.0 - flat);
        Vec3::new(a.cos(), y, a.sin()).normalize_or_zero()
    }

    /// A point in a disc of `radius` on the ground plane.
    pub(super) fn disc(&mut self, radius: f32) -> Vec3 {
        let a = self.range(0.0, TAU);
        let r = radius * self.next().sqrt();
        Vec3::new(a.cos() * r, 0.0, a.sin() * r)
    }
}

// ---------------------------------------------------------------------------
// Textures
// ---------------------------------------------------------------------------

/// The procedural textures: white, their shape in the alpha channel, tinted by the material.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Tex {
    None,
    Glow,
    Ring,
    RuneCircle,
    RuneHex,
    RuneFel,
    RuneSpiral,
    Cracks,
    Feather,
    Petal,
    Leaf,
    Smoke,
    Star,
    Streak,
    Crescent,
    Skull,
    Arc,
    Spiral,
    /// A pane: a bright rounded rim around a faint fill.
    Plate,
}

const TEX_SIZE: usize = 128;

fn tex_image(tex: Tex, seed: u64) -> Image {
    let n = TEX_SIZE;
    let mut data = vec![0u8; n * n * 4];
    let mut rng = Rng(seed | 1);
    // Cracks and smoke are drawn into a field first.
    let mut field = vec![0f32; n * n];
    match tex {
        Tex::Cracks => {
            for branch in 0..9 {
                let mut a = branch as f32 / 9.0 * TAU + rng.signed() * 0.3;
                let (mut x, mut y) = (0.5f32, 0.5f32);
                for _ in 0..70 {
                    a += rng.signed() * 0.45;
                    x += a.cos() * 0.007;
                    y += a.sin() * 0.007;
                    let (px, py) = ((x * n as f32) as i32, (y * n as f32) as i32);
                    for dy in -1..=1 {
                        for dx in -1..=1 {
                            let (qx, qy) = (px + dx, py + dy);
                            if qx >= 0 && qy >= 0 && (qx as usize) < n && (qy as usize) < n {
                                let v = if dx == 0 && dy == 0 { 1.0 } else { 0.45 };
                                let cell = &mut field[qy as usize * n + qx as usize];
                                *cell = cell.max(v);
                            }
                        }
                    }
                    if x < 0.02 || x > 0.98 || y < 0.02 || y > 0.98 {
                        break;
                    }
                }
            }
        }
        Tex::Smoke => {
            for _ in 0..14 {
                let (cx, cy) = (rng.range(0.3, 0.7), rng.range(0.3, 0.7));
                let r = rng.range(0.12, 0.26);
                for j in 0..n {
                    for i in 0..n {
                        let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
                        let d = ((u - cx).powi(2) + (v - cy).powi(2)).sqrt() / r;
                        if d < 1.0 {
                            field[j * n + i] += (1.0 - d * d) * 0.35;
                        }
                    }
                }
            }
        }
        _ => {}
    }
    for j in 0..n {
        for i in 0..n {
            let u = (i as f32 + 0.5) / n as f32 * 2.0 - 1.0;
            let v = (j as f32 + 0.5) / n as f32 * 2.0 - 1.0;
            let r = (u * u + v * v).sqrt();
            let a = v.atan2(u);
            let soft = |d: f32, w: f32| (1.0 - (d / w).abs()).clamp(0.0, 1.0);
            let alpha: f32 = match tex {
                Tex::None => 1.0,
                Tex::Glow => (1.0 - r).clamp(0.0, 1.0).powf(2.2),
                Tex::Ring => soft(r - 0.82, 0.12).powf(1.5) + soft(r - 0.82, 0.3) * 0.25,
                Tex::RuneCircle => {
                    let rings = soft(r - 0.92, 0.035) + soft(r - 0.78, 0.025) + soft(r - 0.42, 0.03);
                    // glyph marks between the two outer rings
                    let seg = (a / TAU * 24.0).rem_euclid(1.0);
                    let glyph = if r > 0.8 && r < 0.9 && (seg < 0.15 || (seg > 0.4 && seg < 0.5)) { 0.9 } else { 0.0 };
                    // spokes inside
                    let spoke = (a / TAU * 8.0).rem_euclid(1.0);
                    let spokes = if r > 0.42 && r < 0.78 { soft(spoke - 0.5, 0.04) * 0.8 } else { 0.0 };
                    let center = (1.0 - r / 0.3).clamp(0.0, 1.0) * 0.5;
                    (rings + glyph + spokes + center).min(1.0)
                }
                Tex::RuneHex => {
                    let ring = soft(r - 0.92, 0.035) + soft(r - 0.6, 0.02);
                    // two triangles (a hexagram) and a hexagon
                    let mut lines = 0.0f32;
                    for k in 0..6 {
                        let t = k as f32 / 6.0 * TAU + PI / 2.0;
                        let (nx, ny) = (t.cos(), t.sin());
                        let d = u * nx + v * ny;
                        lines = lines.max(soft(d - 0.46, 0.025) * if r < 0.95 { 1.0 } else { 0.0 });
                        lines = lines.max(soft(d - 0.3, 0.02) * if r < 0.62 { 1.0 } else { 0.0 });
                    }
                    (ring + lines).min(1.0)
                }
                Tex::RuneFel => {
                    let ring = soft(r - 0.9, 0.04) + soft(r - 0.74, 0.02);
                    // a five-pointed star
                    let mut lines = 0.0f32;
                    for k in 0..5 {
                        let t1 = k as f32 / 5.0 * TAU + PI / 2.0;
                        let t2 = (k as f32 + 2.0) / 5.0 * TAU + PI / 2.0;
                        let (ax, ay, bx, by) = (t1.cos() * 0.74, t1.sin() * 0.74, t2.cos() * 0.74, t2.sin() * 0.74);
                        let (dx, dy) = (bx - ax, by - ay);
                        let len2 = dx * dx + dy * dy;
                        let t = (((u - ax) * dx + (v - ay) * dy) / len2).clamp(0.0, 1.0);
                        let (px, py) = (ax + dx * t - u, ay + dy * t - v);
                        lines = lines.max(soft((px * px + py * py).sqrt(), 0.03));
                    }
                    let spikes = if r > 0.9 && r < 1.0 && (a / TAU * 16.0).rem_euclid(1.0) < 0.2 { 1.0 } else { 0.0 };
                    (ring + lines + spikes).min(1.0)
                }
                Tex::RuneSpiral => {
                    let ring = soft(r - 0.9, 0.04);
                    let spiral = soft(((a + r * 9.0) / TAU * 3.0).rem_euclid(1.0) - 0.5, 0.12) * if r < 0.88 { r } else { 0.0 };
                    (ring + spiral).min(1.0)
                }
                Tex::Cracks => {
                    let f = field[j * n + i];
                    f * (1.0 - r).clamp(0.0, 1.0).powf(0.4)
                }
                Tex::Feather => {
                    // a long rounded feather along v, with a spine
                    let w = 0.38 * (1.0 - v * v).max(0.0).sqrt() * (0.6 + 0.4 * (1.0 - v));
                    let body = (1.0 - (u.abs() / w.max(0.001))).clamp(0.0, 1.0).powf(0.5);
                    let spine = soft(u, 0.05) * if v.abs() < 0.95 { 1.0 } else { 0.0 };
                    (body * 0.8 + spine * 0.4).min(1.0)
                }
                Tex::Petal => {
                    let w = 0.6 * (1.0 - ((v + 0.2) / 1.2).powi(2)).max(0.0);
                    (1.0 - (u.abs() / w.max(0.001))).clamp(0.0, 1.0).powf(0.6) * if v > -1.0 { 1.0 } else { 0.0 }
                }
                Tex::Leaf => {
                    let w = 0.5 * (1.0 - v * v).max(0.0);
                    let body = (1.0 - (u.abs() / w.max(0.001))).clamp(0.0, 1.0).powf(0.4);
                    let vein = soft(u, 0.04) * 0.4;
                    (body + vein).min(1.0)
                }
                Tex::Smoke => (field[j * n + i] * (1.0 - r).clamp(0.0, 1.0)).min(1.0),
                Tex::Star => {
                    let cross = (1.0 - (u.abs() * 9.0).min(1.0)) * (1.0 - v.abs()) + (1.0 - (v.abs() * 9.0).min(1.0)) * (1.0 - u.abs());
                    (cross + (1.0 - r * 2.5).clamp(0.0, 1.0)).min(1.0)
                }
                // Bright down its middle across the width (u), even along its length (v), as a
                // strip lays it.
                Tex::Streak => (1.0 - u.abs()).powf(2.0) * (1.0 - v.abs().powf(10.0)),
                Tex::Crescent => {
                    let outer = soft(r - 0.75, 0.2).max(if r < 0.75 { 1.0 } else { 0.0 });
                    let (ix, iy) = (u - 0.32, v - 0.12);
                    let inner = (ix * ix + iy * iy).sqrt() < 0.7;
                    if inner { 0.0 } else { outer * (1.0 - r).clamp(0.0, 1.0).powf(0.3) }
                }
                Tex::Skull => {
                    let head = if ((u / 0.7).powi(2) + ((v + 0.12) / 0.65).powi(2)) < 1.0 { 1.0 } else { 0.0 };
                    let jaw = if u.abs() < 0.38 && v > 0.35 && v < 0.75 { 1.0 } else { 0.0 };
                    let eye = |cx: f32| ((u - cx).powi(2) + (v + 0.05).powi(2)).sqrt() < 0.17;
                    let nose = ((u).abs() < 0.07) && v > 0.18 && v < 0.33;
                    let teeth = v > 0.5 && v < 0.62 && (u * 10.0).rem_euclid(1.0) < 0.2 && u.abs() < 0.34;
                    if eye(-0.27) || eye(0.27) || nose || teeth { 0.0 } else { f32::max(head, jaw) * 0.95 }
                }
                Tex::Arc => {
                    // a crescent-shaped swoosh, bright at its leading edge
                    let band = soft(r - 0.78, 0.18);
                    let lead = ((a + PI) / TAU).clamp(0.0, 1.0);
                    if v > 0.0 { band * lead.powf(1.5) } else { 0.0 }
                }
                Tex::Plate => {
                    let (ax, ay) = (u.abs(), v.abs());
                    let edge = (ax.max(ay) - 0.82).abs();
                    let rim = (1.0 - edge / 0.1).clamp(0.0, 1.0);
                    let inside = if ax < 0.9 && ay < 0.9 { 0.22 } else { 0.0 };
                    let shine = if (u + v - 0.3).abs() < 0.1 && ax < 0.8 && ay < 0.8 { 0.35 } else { 0.0 };
                    (rim + inside + shine).min(1.0)
                }
                Tex::Spiral => {
                    let arms = soft(((a + r * 7.0) / TAU * 4.0).rem_euclid(1.0) - 0.5, 0.18);
                    arms * (1.0 - r).clamp(0.0, 1.0).powf(0.6) + (1.0 - r * 3.0).clamp(0.0, 1.0)
                }
            };
            let k = (j * n + i) * 4;
            data[k] = 255;
            data[k + 1] = 255;
            data[k + 2] = 255;
            data[k + 3] = (alpha.clamp(0.0, 1.0) * 255.0) as u8;
        }
    }
    Image::new(
        Extent3d { width: n as u32, height: n as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

// ---------------------------------------------------------------------------
// Meshes
// ---------------------------------------------------------------------------

/// A shape revolved around the Y axis: `profile` is (radius, height) from bottom to top.
fn lathe(profile: &[(f32, f32)], segments: usize) -> Mesh {
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut uvs = Vec::new();
    let mut indices = Vec::new();
    for (pi, &(r, y)) in profile.iter().enumerate() {
        for s in 0..=segments {
            let a = s as f32 / segments as f32 * TAU;
            positions.push([a.cos() * r, y, a.sin() * r]);
            normals.push([a.cos(), 0.3, a.sin()]);
            uvs.push([s as f32 / segments as f32, pi as f32 / (profile.len() - 1) as f32]);
        }
    }
    let row = segments as u32 + 1;
    for p in 0..profile.len() as u32 - 1 {
        for s in 0..segments as u32 {
            let a = p * row + s;
            let b = a + row;
            indices.extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_indices(Indices::U32(indices))
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Shape {
    /// A camera-facing square, 1 x 1.
    Quad,
    /// A flat square on the ground, 1 x 1.
    Ground,
    Sphere,
    /// A low-poly ball: crystals, shards, rocks.
    Gem,
    /// Radius 0.5, height 1, along Y.
    Cylinder,
    /// Radius 0.5, height 1, point up.
    Cone,
    Cube,
    /// A ring around Y, outer radius 1, tube 0.12.
    Torus,
    /// A hexagonal plate, radius 0.5, height 1.
    Hex,
    Bell,
    /// A see-through dome (open at the bottom), radius 1.
    Dome,
}

#[derive(Resource)]
pub(super) struct Kit {
    meshes: HashMap<Shape, Handle<Mesh>>,
    textures: HashMap<Tex, Handle<Image>>,
}

impl Kit {
    pub(super) fn mesh(&self, shape: Shape) -> Handle<Mesh> {
        self.meshes[&shape].clone()
    }
}

pub(super) fn build_kit(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut images: ResMut<Assets<Image>>) {
    let mut m = HashMap::new();
    m.insert(Shape::Quad, meshes.add(Rectangle::new(1.0, 1.0)));
    m.insert(Shape::Ground, meshes.add(Plane3d::default().mesh().size(1.0, 1.0).build()));
    m.insert(Shape::Sphere, meshes.add(Sphere::new(0.5).mesh().ico(3).expect("sphere")));
    m.insert(Shape::Gem, meshes.add(Sphere::new(0.5).mesh().ico(0).expect("gem")));
    m.insert(Shape::Cylinder, meshes.add(Cylinder::new(0.5, 1.0)));
    m.insert(Shape::Cone, meshes.add(Cone { radius: 0.5, height: 1.0 }));
    m.insert(Shape::Cube, meshes.add(Cuboid::new(1.0, 1.0, 1.0)));
    m.insert(Shape::Torus, meshes.add(Torus::new(0.88, 1.0)));
    m.insert(Shape::Hex, meshes.add(Cylinder::new(0.5, 1.0).mesh().resolution(6).build()));
    m.insert(
        Shape::Bell,
        meshes.add(lathe(
            &[(1.0, 0.0), (0.95, 0.08), (0.7, 0.35), (0.6, 0.7), (0.52, 1.0), (0.3, 1.12), (0.0, 1.16)],
            28,
        )),
    );
    let dome: Vec<(f32, f32)> = (0..=10).map(|i| {
        let a = i as f32 / 10.0 * PI / 2.0;
        (a.cos(), a.sin())
    }).collect();
    m.insert(Shape::Dome, meshes.add(lathe(&dome, 32)));
    let mut t = HashMap::new();
    for (i, tex) in [
        Tex::None, Tex::Glow, Tex::Ring, Tex::RuneCircle, Tex::RuneHex, Tex::RuneFel, Tex::RuneSpiral, Tex::Cracks,
        Tex::Feather, Tex::Petal, Tex::Leaf, Tex::Smoke, Tex::Star, Tex::Streak, Tex::Crescent, Tex::Skull, Tex::Arc,
        Tex::Spiral, Tex::Plate,
    ]
    .into_iter()
    .enumerate()
    {
        t.insert(tex, images.add(tex_image(tex, 0x5eed + i as u64 * 7919)));
    }
    commands.insert_resource(Kit { meshes: m, textures: t });
}

// ---------------------------------------------------------------------------
// Materials
// ---------------------------------------------------------------------------

/// How a part blends: glowing (additive) or solid-ish (alpha blended: smoke, stone, vines).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Blend {
    Glow,
    Solid,
}

/// How much a glowing part's backing covers what is behind it ([`Painter::backing`]).
const BACKING: f32 = 0.45;

#[derive(Resource, Default)]
pub(super) struct MatCache(HashMap<(u32, Tex, Blend), Handle<StandardMaterial>>);

fn color_key(c: LinearRgba) -> u32 {
    let q = |x: f32| (x.clamp(0.0, 4.0) * 63.0) as u32 & 0xff;
    q(c.red) | q(c.green) << 8 | q(c.blue) << 16 | q(c.alpha) << 24
}

fn material(kit: &Kit, color: LinearRgba, tex: Tex, blend: Blend) -> StandardMaterial {
    StandardMaterial {
        base_color: Color::LinearRgba(color),
        base_color_texture: if tex == Tex::None { None } else { Some(kit.textures[&tex].clone()) },
        unlit: true,
        alpha_mode: match blend {
            Blend::Glow => AlphaMode::Add,
            Blend::Solid => AlphaMode::Blend,
        },
        cull_mode: None,
        double_sided: true,
        fog_enabled: false,
        ..default()
    }
}

// ---------------------------------------------------------------------------
// Parts and their animation
// ---------------------------------------------------------------------------

/// One piece of an effect: how long it lives, how it moves, grows and fades.
#[derive(Component, Clone)]
pub(super) struct Part {
    pub(super) age: f32,
    pub(super) life: f32,
    pub(super) fade_in: f32,
    pub(super) fade_out: f32,
    pub(super) size0: Vec3,
    pub(super) size1: Vec3,
    pub(super) vel: Vec3,
    pub(super) gravity: f32,
    pub(super) drag: f32,
    pub(super) spin: Vec3,
    /// The material is this part's own: its alpha follows the fades (else the part shrinks).
    pub(super) own_material: bool,
    pub(super) alpha: f32,
    /// Flickers its brightness (fire, lightning).
    pub(super) flicker: f32,
    /// Light only: no coloured backing ([`Painter::backing`]), for big see-through shapes.
    pub(super) bare: bool,
}

impl Part {
    pub(super) fn new(life: f32, size: f32) -> Self {
        Self {
            age: 0.0,
            life,
            fade_in: 0.0,
            fade_out: (life * 0.35).min(0.6),
            size0: Vec3::splat(size),
            size1: Vec3::splat(size),
            vel: Vec3::ZERO,
            gravity: 0.0,
            drag: 0.0,
            spin: Vec3::ZERO,
            own_material: false,
            alpha: 1.0,
            flicker: 0.0,
            bare: false,
        }
    }
    pub(super) fn forever(size: f32) -> Self {
        let mut p = Self::new(f32::INFINITY, size);
        p.fade_out = 0.0;
        p.fade_in = 0.25;
        p
    }
    pub(super) fn grow(mut self, to: f32) -> Self {
        self.size1 = self.size0 * to;
        self
    }
    pub(super) fn sized(mut self, from: Vec3, to: Vec3) -> Self {
        self.size0 = from;
        self.size1 = to;
        self
    }
    pub(super) fn vel(mut self, v: Vec3) -> Self {
        self.vel = v;
        self
    }
    pub(super) fn gravity(mut self, g: f32) -> Self {
        self.gravity = g;
        self
    }
    pub(super) fn drag(mut self, d: f32) -> Self {
        self.drag = d;
        self
    }
    pub(super) fn spin(mut self, s: Vec3) -> Self {
        self.spin = s;
        self
    }
    pub(super) fn fades(mut self, fade_in: f32, fade_out: f32) -> Self {
        self.fade_in = fade_in;
        self.fade_out = fade_out;
        self
    }
    pub(super) fn own(mut self, alpha: f32) -> Self {
        self.own_material = true;
        self.alpha = alpha;
        self
    }
    pub(super) fn flicker(mut self, f: f32) -> Self {
        self.flicker = f;
        self
    }
    pub(super) fn bare(mut self) -> Self {
        self.bare = true;
        self
    }

    fn fade(&self) -> f32 {
        let mut f = 1.0f32;
        if self.fade_in > 0.0 {
            f = f.min(self.age / self.fade_in);
        }
        if self.life.is_finite() && self.fade_out > 0.0 {
            f = f.min((self.life - self.age) / self.fade_out);
        }
        f.clamp(0.0, 1.0)
    }
}

/// Turns to face the camera every frame.
#[derive(Component)]
pub(super) struct Billboard;

/// Circles its parent: radius, turns per second, height, phase, and a bob.
#[derive(Component)]
pub(super) struct Orbit {
    pub(super) radius: f32,
    pub(super) speed: f32,
    pub(super) height: f32,
    pub(super) phase: f32,
    pub(super) bob: f32,
    /// Keep facing along the circle (plates, knives) rather than its own rotation.
    pub(super) face: bool,
}

/// Where a beam or projectile end sits.
#[derive(Clone, Copy, Debug)]
pub(super) enum Anchor {
    Unit(Entity, f32),
    Point(Vec3),
}

/// A camera-facing strip from one anchor to another: beams, chains, lightning, streaks.
#[derive(Component)]
pub(super) struct Strip {
    pub(super) a: Anchor,
    pub(super) b: Anchor,
    pub(super) width: f32,
    /// Sideways wobble, in yards (tendrils).
    pub(super) wave: f32,
    /// This strip is one segment `i` of `n` along the line, jittered `jitter` yards (lightning).
    pub(super) segment: Option<(u32, u32, f32)>,
}

/// A run of links between two anchors (chains), re-laid every frame.
#[derive(Component)]
pub(super) struct Links {
    pub(super) a: Anchor,
    pub(super) b: Anchor,
    pub(super) spacing: f32,
    pub(super) size: f32,
}

/// One link of a chain: its index among its parent's links.
#[derive(Component)]
pub(super) struct Link(pub(super) u32);

/// Sprays particles from where it is.
#[derive(Component, Clone)]
pub(super) struct Emitter {
    pub(super) rate: f32,
    pub(super) acc: f32,
    pub(super) spray: Spray,
}

/// What an emitter sprays.
#[derive(Clone)]
pub(super) struct Spray {
    pub(super) tex: Tex,
    pub(super) blend: Blend,
    pub(super) color: LinearRgba,
    pub(super) color2: LinearRgba,
    pub(super) size: (f32, f32),
    pub(super) life: (f32, f32),
    /// Spawn within this many yards of the emitter (a disc), and this high (min, max).
    pub(super) spread: f32,
    pub(super) height: (f32, f32),
    pub(super) speed: (f32, f32),
    /// Velocity added to every particle (rising embers, falling drips).
    pub(super) lift: Vec3,
    pub(super) gravity: f32,
    pub(super) grow: f32,
    /// Particles fly outward from the emitter's axis rather than any way.
    pub(super) outward: bool,
}

impl Spray {
    pub(super) fn glow(color: LinearRgba) -> Self {
        Self {
            tex: Tex::Glow,
            blend: Blend::Glow,
            color,
            color2: color,
            size: (0.25, 0.45),
            life: (0.4, 0.8),
            spread: 0.0,
            height: (0.0, 0.0),
            speed: (0.0, 0.6),
            lift: Vec3::ZERO,
            gravity: 0.0,
            grow: 0.3,
            outward: false,
        }
    }
}

/// Flies to an anchor and then plays what it carries there.
#[derive(Component)]
pub(super) struct Flight {
    pub(super) from: Vec3,
    pub(super) to: Anchor,
    pub(super) speed: f32,
    pub(super) arc: f32,
    pub(super) t: f32,
    pub(super) dur: f32,
    /// Point the part along its flight.
    pub(super) align: bool,
    pub(super) arrive: Option<super::Arrival>,
}

/// Follows a unit by position only (not its turning).
#[derive(Component)]
pub(super) struct Follow {
    pub(super) unit: Entity,
    pub(super) offset: Vec3,
}

/// Grows from nothing and settles (an ease-out pop), for parts that should appear with a snap.
#[derive(Component)]
pub(super) struct Pop(pub(super) f32);

// ---------------------------------------------------------------------------
// Spawning
// ---------------------------------------------------------------------------

/// Everything an effect needs to put parts in the world.
pub(super) struct Painter<'a, 'w, 's> {
    pub(super) commands: &'a mut Commands<'w, 's>,
    pub(super) kit: &'a Kit,
    pub(super) mats: &'a mut Assets<StandardMaterial>,
    pub(super) cache: &'a mut MatCache,
    pub(super) rng: &'a mut Rng,
    /// How big the look is drawn (the card evolutions' `size=`): every free part, holder, spray
    /// and strip grows by it; parts under a holder grow with their holder.
    pub(super) scale: f32,
}

impl Painter<'_, '_, '_> {
    /// A free part (no parent) at the look's size.
    fn sized_free(&self, mut part: Part, parent: Option<Entity>) -> Part {
        if parent.is_none() && self.scale != 1.0 {
            part.size0 *= self.scale;
            part.size1 *= self.scale;
        }
        part
    }

    /// A spray at the look's size: its particles fly free, so none grows with a holder.
    fn sized_spray(&self, spray: &Spray) -> Spray {
        let s = self.scale;
        Spray { size: (spray.size.0 * s, spray.size.1 * s), spread: spray.spread * s, speed: (spray.speed.0 * s, spray.speed.1 * s), ..spray.clone() }
    }

    pub(super) fn mat(&mut self, color: LinearRgba, tex: Tex, blend: Blend, own: bool) -> Handle<StandardMaterial> {
        if own {
            return self.mats.add(material(self.kit, color, tex, blend));
        }
        let key = (color_key(color), tex, blend);
        if let Some(h) = self.cache.0.get(&key) {
            return h.clone();
        }
        let h = self.mats.add(material(self.kit, color, tex, blend));
        self.cache.0.insert(key, h.clone());
        h
    }

    /// A part with a mesh, at a transform, under an optional parent.
    pub(super) fn part(
        &mut self,
        shape: Shape,
        transform: Transform,
        color: LinearRgba,
        tex: Tex,
        blend: Blend,
        part: Part,
        parent: Option<Entity>,
    ) -> Entity {
        let part = self.sized_free(part, parent);
        let material = self.mat(color, tex, blend, part.own_material);
        let mut transform = transform;
        transform.scale = part.size0;
        let backing = (blend == Blend::Glow && !part.bare).then(|| part.clone());
        let mut e = self.commands.spawn((
            Mesh3d(self.kit.mesh(shape)),
            MeshMaterial3d(material),
            transform,
            Visibility::default(),
            part,
        ));
        if shape == Shape::Quad {
            e.insert(Billboard);
        }
        if let Some(parent) = parent {
            e.insert(ChildOf(parent));
        }
        let id = e.id();
        if let Some(part) = backing {
            self.backing(id, shape, color, tex, part);
        }
        id
    }

    /// A glowing part's coloured backing. Glows add light, which a sunlit ground swallows (gold
    /// on desert sand is invisible), so each also gets a translucent layer of its own colour.
    fn backing(&mut self, owner: Entity, shape: Shape, color: LinearRgba, tex: Tex, mut part: Part) {
        let c = LinearRgba::new(color.red.min(1.0) * 0.85, color.green.min(1.0) * 0.85, color.blue.min(1.0) * 0.85, BACKING);
        part.size0 = Vec3::ONE;
        part.size1 = Vec3::ONE;
        part.vel = Vec3::ZERO;
        part.gravity = 0.0;
        part.spin = Vec3::ZERO;
        part.alpha *= BACKING;
        part.flicker = 0.0;
        let material = self.mat(c, tex, Blend::Solid, part.own_material);
        self.commands.spawn((Mesh3d(self.kit.mesh(shape)), MeshMaterial3d(material), Transform::IDENTITY, Visibility::default(), part, ChildOf(owner)));
    }

    /// A camera-facing glowing sprite.
    pub(super) fn sprite(&mut self, pos: Vec3, tex: Tex, color: LinearRgba, part: Part, parent: Option<Entity>) -> Entity {
        self.part(Shape::Quad, Transform::from_translation(pos), color, tex, Blend::Glow, part, parent)
    }

    /// An empty holder other parts hang from.
    pub(super) fn holder(&mut self, transform: Transform, part: Part, parent: Option<Entity>) -> Entity {
        let part = self.sized_free(part, parent);
        let mut e = self.commands.spawn((transform, Visibility::default(), part));
        if let Some(parent) = parent {
            e.insert(ChildOf(parent));
        }
        e.id()
    }

    /// `count` particles thrown out from a point.
    pub(super) fn burst(&mut self, pos: Vec3, count: u32, spray: &Spray) {
        for _ in 0..count {
            self.spray_one(pos, spray);
        }
    }

    pub(super) fn spray_one(&mut self, pos: Vec3, spray: &Spray) {
        let sized;
        let spray = if self.scale != 1.0 {
            sized = self.sized_spray(spray);
            &sized
        } else {
            spray
        };
        let offset = self.rng.disc(spray.spread) + Vec3::Y * self.rng.range(spray.height.0, spray.height.1);
        let dir = if spray.outward {
            (offset * Vec3::new(1.0, 0.0, 1.0)).normalize_or_zero() + Vec3::Y * self.rng.range(0.0, 0.6)
        } else {
            self.rng.dir(0.0)
        };
        let speed = self.rng.range(spray.speed.0, spray.speed.1);
        let size = self.rng.range(spray.size.0, spray.size.1);
        let life = self.rng.range(spray.life.0, spray.life.1);
        let t = self.rng.next();
        let color = spray.color.mix(&spray.color2, t);
        let part = Part::new(life, size)
            .grow(spray.grow)
            .vel(dir * speed + spray.lift)
            .gravity(spray.gravity)
            .drag(0.8)
            .spin(Vec3::new(0.0, 0.0, self.rng.signed() * 3.0));
        let shape = Shape::Quad;
        let material = self.mat(color, spray.tex, spray.blend, false);
        let mut transform = Transform::from_translation(pos + offset);
        transform.scale = part.size0;
        self.commands.spawn((
            Mesh3d(self.kit.mesh(shape)),
            MeshMaterial3d(material),
            transform,
            Visibility::default(),
            part,
            Billboard,
        ));
    }

    /// An emitter at a point or on a unit, spraying for `life` seconds.
    pub(super) fn emitter(&mut self, transform: Transform, rate: f32, spray: Spray, life: f32, parent: Option<Entity>) -> Entity {
        // [`emit`] sprays at size 1: the look's size goes into the spray now.
        let spray = if self.scale != 1.0 { self.sized_spray(&spray) } else { spray };
        let mut e = self.commands.spawn((
            transform,
            Visibility::default(),
            Part::new(life, 1.0).fades(0.0, 0.0),
            Emitter { rate, acc: 0.0, spray },
        ));
        if let Some(parent) = parent {
            e.insert(ChildOf(parent));
        }
        e.id()
    }

    /// A camera-facing strip between two anchors.
    pub(super) fn strip(&mut self, a: Anchor, b: Anchor, width: f32, color: LinearRgba, tex: Tex, part: Part) -> Entity {
        let width = width * self.scale;
        let material = self.mat(color, tex, Blend::Glow, part.own_material);
        let backing = part.clone();
        let id = self
            .commands
            .spawn((
                Mesh3d(self.kit.mesh(Shape::Quad)),
                MeshMaterial3d(material),
                Transform::default(),
                Visibility::default(),
                part,
                Strip { a, b, width, wave: 0.0, segment: None },
            ))
            .id();
        self.backing(id, Shape::Quad, color, tex, backing);
        id
    }
}

// ---------------------------------------------------------------------------
// Systems
// ---------------------------------------------------------------------------

pub(super) fn anchor_pos(anchor: Anchor, units: &Query<&GlobalTransform>) -> Option<Vec3> {
    match anchor {
        Anchor::Point(p) => Some(p),
        Anchor::Unit(e, h) => units.get(e).ok().map(|g| g.translation() + Vec3::Y * h),
    }
}

pub(super) fn tick_parts(
    mut commands: Commands,
    time: Res<Time>,
    mut parts: Query<(Entity, &mut Part, &mut Transform, Option<&MeshMaterial3d<StandardMaterial>>, Option<&Pop>)>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let dt = time.delta_secs().min(0.1);
    let now = time.elapsed_secs();
    for (entity, mut part, mut transform, material, pop) in &mut parts {
        part.age += dt;
        if part.age >= part.life {
            commands.entity(entity).despawn();
            continue;
        }
        if part.vel != Vec3::ZERO || part.gravity != 0.0 {
            let drag = (1.0 - part.drag * dt).max(0.0);
            part.vel.y -= part.gravity * dt;
            part.vel *= drag;
            let v = part.vel;
            transform.translation += v * dt;
        }
        if part.spin != Vec3::ZERO {
            let s = part.spin * dt;
            transform.rotate_local(Quat::from_euler(EulerRot::XYZ, s.x, s.y, s.z));
        }
        let t = if part.life.is_finite() { part.age / part.life } else { 0.0 };
        let mut size = part.size0.lerp(part.size1, t);
        if let Some(pop) = pop {
            let k = (part.age / pop.0).clamp(0.0, 1.0);
            size *= 1.0 - (1.0 - k).powi(3);
        }
        let fade = part.fade();
        if part.own_material {
            if let Some(handle) = material {
                if let Some(mat) = mats.get_mut(&handle.0) {
                    let flick = if part.flicker > 0.0 { 1.0 - part.flicker * (0.5 + 0.5 * (now * 37.0 + (entity.to_bits() % 997) as f32).sin()) } else { 1.0 };
                    let mut c = mat.base_color.to_linear();
                    c.alpha = part.alpha * fade * flick;
                    mat.base_color = Color::LinearRgba(c);
                }
            }
            transform.scale = size;
        } else {
            transform.scale = size * fade;
        }
    }
}

pub(super) fn face_camera(
    camera: Query<&GlobalTransform, With<benilla_world::view::WorldCamera>>,
    mut boards: Query<(&mut Transform, &GlobalTransform, &Part), (With<Billboard>, Without<Strip>)>,
) {
    let Ok(camera) = camera.single() else { return };
    let cam = camera.rotation();
    for (mut transform, global, part) in &mut boards {
        let spin_z = part.spin.z * part.age;
        let world_now = global.rotation();
        let parent = world_now * transform.rotation.inverse();
        transform.rotation = parent.inverse() * cam * Quat::from_rotation_z(spin_z);
    }
}

pub(super) fn orbit(mut orbiters: Query<(&Orbit, &Part, &mut Transform)>) {
    for (orbit, part, mut transform) in &mut orbiters {
        let a = orbit.phase + part.age * orbit.speed * TAU;
        transform.translation = Vec3::new(a.cos() * orbit.radius, orbit.height + (part.age * 2.3 + orbit.phase).sin() * orbit.bob, a.sin() * orbit.radius);
        if orbit.face {
            // Facing out from the middle.
            transform.rotation = Quat::from_rotation_y(PI / 2.0 - a);
        }
    }
}

pub(super) fn follow(mut commands: Commands, units: Query<&GlobalTransform>, mut followers: Query<(Entity, &Follow, &mut Transform)>) {
    for (entity, follow, mut transform) in &mut followers {
        match units.get(follow.unit) {
            Ok(g) => transform.translation = g.translation() + follow.offset,
            Err(_) => commands.entity(entity).despawn(),
        }
    }
}

pub(super) fn lay_strips(
    mut commands: Commands,
    camera: Query<&GlobalTransform, With<benilla_world::view::WorldCamera>>,
    units: Query<&GlobalTransform>,
    mut strips: Query<(Entity, &Strip, &Part, &mut Transform)>,
) {
    let Ok(camera) = camera.single() else { return };
    let cam = camera.translation();
    for (entity, strip, part, mut transform) in &mut strips {
        let (Some(mut a), Some(mut b)) = (anchor_pos(strip.a, &units), anchor_pos(strip.b, &units)) else {
            commands.entity(entity).despawn();
            continue;
        };
        if let Some((i, n, jitter)) = strip.segment {
            // One piece of a jagged bolt: its own slice of the line, ends nudged sideways.
            let (s0, s1) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
            let dir = b - a;
            let side = dir.cross(Vec3::Y).normalize_or(Vec3::X);
            let up = side.cross(dir).normalize_or(Vec3::Y);
            let seed = (part.age * 20.0).floor() as u32;
            let jit = |k: u32| -> Vec3 {
                if k == 0 || k == n {
                    return Vec3::ZERO;
                }
                let h = (k.wrapping_mul(2654435761) ^ seed.wrapping_mul(40503)) as f32 / u32::MAX as f32;
                let h2 = (k.wrapping_mul(97531) ^ seed.wrapping_mul(1013904223)) as f32 / u32::MAX as f32;
                side * (h * 2.0 - 1.0) * jitter + up * (h2 * 2.0 - 1.0) * jitter
            };
            let (pa, pb) = (a + dir * s0 + jit(i), a + dir * s1 + jit(i + 1));
            a = pa;
            b = pb;
        }
        let mid = (a + b) * 0.5;
        let along = b - a;
        let len = along.length().max(0.01);
        let y = along / len;
        let to_cam = (cam - mid).normalize_or(Vec3::Z);
        let x = y.cross(to_cam).normalize_or(Vec3::X);
        let z = x.cross(y);
        let wave = if strip.wave > 0.0 { x * (part.age * 18.0).sin() * strip.wave } else { Vec3::ZERO };
        transform.translation = mid + wave;
        transform.rotation = Quat::from_mat3(&Mat3::from_cols(x, y, z));
        let fade = if part.own_material { 1.0 } else { part.fade_scale() };
        transform.scale = Vec3::new(strip.width * fade, len, 1.0);
    }
}

impl Part {
    fn fade_scale(&self) -> f32 {
        self.fade()
    }
}

pub(super) fn lay_links(
    mut commands: Commands,
    units: Query<&GlobalTransform>,
    chains: Query<(Entity, &Links, &Children)>,
    mut links: Query<(&Link, &mut Transform, &mut Visibility)>,
) {
    for (entity, chain, children) in &chains {
        let (Some(a), Some(b)) = (anchor_pos(chain.a, &units), anchor_pos(chain.b, &units)) else {
            commands.entity(entity).despawn();
            continue;
        };
        let along = b - a;
        let len = along.length();
        let dir = along.normalize_or(Vec3::X);
        let count = (len / chain.spacing).floor() as u32;
        let base = Quat::from_rotation_arc(Vec3::Y, dir);
        for child in children.iter() {
            if let Ok((link, mut transform, mut visible)) = links.get_mut(child) {
                if link.0 >= count {
                    *visible = Visibility::Hidden;
                    continue;
                }
                *visible = Visibility::Inherited;
                // Links lie along the chain, every other one turned a quarter.
                let twist = if link.0 % 2 == 0 { 0.0 } else { PI / 2.0 };
                let sag = (link.0 as f32 / count.max(1) as f32 * PI).sin() * len * 0.04;
                transform.translation = a + dir * (link.0 as f32 + 0.5) * chain.spacing - Vec3::Y * sag;
                transform.rotation = base * Quat::from_rotation_y(twist) * Quat::from_rotation_x(PI / 2.0);
                transform.scale = Vec3::new(chain.size * 0.55, chain.size * 0.55, chain.size);
            }
        }
    }
}

pub(super) fn emit(
    mut commands: Commands,
    time: Res<Time>,
    kit: Option<Res<Kit>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut cache: ResMut<MatCache>,
    mut rng: ResMut<Rng>,
    mut emitters: Query<(&mut Emitter, &GlobalTransform)>,
) {
    let Some(kit) = kit else { return };
    let dt = time.delta_secs().min(0.1);
    let mut painter = Painter { commands: &mut commands, kit: &kit, mats: &mut mats, cache: &mut cache, rng: &mut rng, scale: 1.0 };
    for (mut emitter, global) in &mut emitters {
        emitter.acc += emitter.rate * dt;
        let pos = global.translation();
        while emitter.acc >= 1.0 {
            emitter.acc -= 1.0;
            let spray = emitter.spray.clone();
            painter.spray_one(pos, &spray);
        }
    }
}

pub(super) fn fly(
    mut commands: Commands,
    time: Res<Time>,
    units: Query<&GlobalTransform>,
    mut flights: Query<(Entity, &mut Flight, &mut Transform)>,
    mut arrived: MessageWriter<super::Arrived>,
) {
    let dt = time.delta_secs().min(0.1);
    for (entity, mut flight, mut transform) in &mut flights {
        let Some(target) = anchor_pos(flight.to, &units) else {
            commands.entity(entity).despawn();
            continue;
        };
        if flight.dur <= 0.0 {
            flight.dur = (flight.from.distance(target) / flight.speed.max(1.0)).clamp(0.15, 3.0);
        }
        flight.t += dt;
        let k = (flight.t / flight.dur).clamp(0.0, 1.0);
        let pos = flight.from.lerp(target, k) + Vec3::Y * (k * PI).sin() * flight.arc;
        if flight.align {
            let ahead = flight.from.lerp(target, (k + 0.02).min(1.0)) + Vec3::Y * ((k + 0.02).min(1.0) * PI).sin() * flight.arc;
            let dir = (ahead - pos).normalize_or(Vec3::Y);
            if dir.length_squared() > 0.0 {
                transform.rotation = Quat::from_rotation_arc(Vec3::Y, dir);
            }
        }
        transform.translation = pos;
        if k >= 1.0 {
            if let Some(arrival) = flight.arrive.take() {
                arrived.write(super::Arrived { at: target, arrival });
            }
            commands.entity(entity).despawn();
        }
    }
}
