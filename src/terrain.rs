//! Procedural height fields. Mesh order is row-major, two triangles per cell.
//! The play runtime uses the same saved vertices as rendering and picking.
use crate::{Id, Scene};
use eframe::egui::{self, Ui};
use glam::{Mat4, Vec2, Vec3};
use std::sync::Arc;

type Vertex = [f32; 6];

#[derive(Clone)]
pub struct Settings {
    pub seed: u32,
    pub size: f32,
    pub relief: f32,
    pub detail: usize,
    pub ruggedness: f32,
    pub biome: usize,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            seed: 37,
            size: 40.,
            relief: 3.4,
            detail: 48,
            ruggedness: 0.45,
            biome: 0,
        }
    }
}
impl Settings {
    pub fn controls(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label("Seed");
            ui.add(egui::DragValue::new(&mut self.seed));
            if ui.button("Shuffle").clicked() {
                self.seed = hash(self.seed.wrapping_add(1)) % 1_000_000;
            }
        });
        ui.add(
            egui::Slider::new(&mut self.size, 14.0..=128.)
                .suffix(" m")
                .text("Width"),
        );
        ui.add(
            egui::Slider::new(&mut self.relief, 0.0..=self.size * 0.135)
                .suffix(" m")
                .text("Relief"),
        );
        ui.add(egui::Slider::new(&mut self.ruggedness, 0.0..=1.).text("Roughness"));
        ui.add(egui::Slider::new(&mut self.detail, 12..=96).text("Grid cells"));
        ui.horizontal_wrapped(|ui| {
            for (i, name) in ["Meadow", "Clay", "Tundra", "Dunes"].iter().enumerate() {
                ui.selectable_value(&mut self.biome, i, *name);
            }
        });
        ui.small(format!(
            "{} triangles. The flat center sits at the world origin.",
            2 * self.detail * self.detail
        ));
    }
    fn elevation(&self, q: Vec2) -> f32 {
        let (x, z) = (q.x, q.y);
        let offset = |n: u32| (hash(self.seed.wrapping_add(n)) % 6283) as f32 * 0.001;
        let main = (9. * x + offset(0)).sin() * (7.2 * z + offset(1)).cos();
        let ridge = (11. * z + 6. * x + offset(2)).cos();
        let crags = (x * 24. + offset(3)).sin() * (z * 29. + offset(4)).sin();
        let edge = ((q.length() - 0.075) * 6.0).clamp(0., 1.);
        let grade = 0.28 + 0.35 * main + 0.22 * ridge + 0.15 * self.ruggedness * crags;
        self.relief * edge * edge * (3. - 2. * edge) * grade
    }
}
fn hash(mut x: u32) -> u32 {
    x = (x ^ (x >> 16)).wrapping_mul(0x7feb352d);
    x = (x ^ (x >> 15)).wrapping_mul(0x846ca68b);
    x ^ (x >> 16)
}
fn blend(a: [f32; 3], b: [f32; 3], u: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + u * (b[i] - a[i]))
}

const ROUTE: [[f32; 2]; 7] = [
    [0., 7.6],
    [-2.5, 5.2],
    [-5.8, 1.3],
    [-2.3, -1.2],
    [2.7, -2.4],
    [4.6, -5.6],
    [0., -8.8],
];
fn trail_distance(p: Vec2) -> f32 {
    let mut nearest = f32::MAX;
    for segment in ROUTE.windows(2) {
        let a = Vec2::from(segment[0]);
        let d = Vec2::from(segment[1]) - a;
        let t = ((p - a).dot(d) / d.length_squared()).clamp(0., 1.);
        nearest = nearest.min((a + d * t).distance_squared(p))
    }
    nearest.sqrt()
}
fn paint(s: &Settings, trail: bool) -> Arc<[u8]> {
    let (base, summit) = match s.biome {
        1 => ([195., 98., 66.], [253., 182., 113.]),
        2 => ([103., 143., 160.], [243., 252., 255.]),
        3 => ([216., 156., 85.], [255., 233., 170.]),
        _ => ([104., 175., 95.], [211., 220., 110.]),
    };
    let mut out = Vec::with_capacity(256 * 256 * 4);
    for y in 0..256 {
        for x in 0..256 {
            let q = Vec2::new((x as f32 + 0.5) / 256. - 0.5, 0.5 - (y as f32 + 0.5) / 256.);
            let grain = (hash(s.seed.wrapping_add(y * 256 + x)) >> 24) as f32 / 255. - 0.5;
            let elevation = s.elevation(q) / s.relief.max(0.01);
            let moss =
                (elevation + 0.08 * (q.x * 30. + q.y * 13.).sin() + 0.05 * grain).clamp(0., 1.);
            let mut col = blend(base, summit, moss);
            if trail {
                let dist = trail_distance(q * s.size) + grain * 0.2;
                let path = blend(
                    [214., 156., 87.],
                    [252., 218., 140.],
                    (1. - dist).clamp(0., 1.),
                );
                col = blend(col, path, ((1.02 - dist) * 7.).clamp(0., 1.));
            }
            for c in col {
                out.push((c + 14. * grain).clamp(0., 255.) as u8)
            }
            out.push(255);
        }
    }
    out.into()
}

pub fn generate(scene: &mut Scene, settings: &Settings) -> Result<Id, String> {
    build(scene, settings, false)
}
fn build(scene: &mut Scene, s: &Settings, trail: bool) -> Result<Id, String> {
    if !(12..=96).contains(&s.detail)
        || !(14.0..=128.).contains(&s.size)
        || !(0.0..=s.size * 0.135 + 0.001).contains(&s.relief)
        || !(0.0..=1.).contains(&s.ruggedness)
    {
        return Err("Terrain settings outside supported range".into());
    }
    let n = s.detail;
    let rise = (s.relief * 2.0).max(0.1);
    let mut points = Vec::with_capacity((n + 1) * (n + 1));
    for z in 0..=n {
        for x in 0..=n {
            let p = Vec2::new(x as f32 / n as f32 - 0.5, z as f32 / n as f32 - 0.5);
            points.push(Vec3::new(p.x, s.elevation(p) / rise, p.y));
        }
    }
    let mut mesh = Vec::with_capacity(n * n * 6);
    for z in 0..n {
        for x in 0..n {
            let i = z * (n + 1) + x;
            for [a, b, c] in [[i, i + n + 1, i + 1], [i + 1, i + n + 1, i + n + 2]] {
                let norm = (points[b] - points[a])
                    .cross(points[c] - points[a])
                    .normalize();
                for p in [points[a], points[b], points[c]] {
                    mesh.push([p.x, p.y, p.z, norm.x, norm.y, norm.z]);
                }
            }
        }
    }
    let mut draft = scene.clone();
    let id = draft.insert(0, "Terrain")?;
    let t = draft.get_mut(id)?;
    t.kind = "Terrain".into();
    t.color = [1.; 3];
    t.scale = [s.size, rise, s.size];
    t.solid = true;
    t.roughness = 1.;
    t.texture = Some(paint(s, trail));
    t.mesh = Some(mesh.into());
    draft.validate()?;
    *scene = draft;
    Ok(id)
}

pub fn triangle_normal(tri: &[Vertex]) -> Vec3 {
    let v = |i: usize| Vec3::from_slice(&tri[i]);
    (v(1) - v(0)).cross(v(2) - v(0))
}
pub fn intersect(tri: &[Vertex], o: Vec3, d: Vec3) -> Option<f32> {
    let v = |i: usize| Vec3::from_slice(&tri[i]);
    let a = v(0);
    let u = v(1) - a;
    let w = v(2) - a;
    let cross = d.cross(w);
    let det = u.dot(cross);
    if det.abs() < 1e-12 {
        return None;
    }
    let rel = o - a;
    let s = rel.dot(cross) / det;
    let t = rel.cross(u).dot(d) / det;
    if s < -0.0001 || t < -0.0001 || s + t > 1.0001 {
        return None;
    }
    let hit = rel.cross(u).dot(w) / det;
    (hit >= 0.).then_some(hit)
}

/// Traverse the XZ grid along the local ray, skipping cells outside its path.
/// A vertical ray over an upright surface visits exactly one cell.
pub fn ray_hit(vertices: &[Vertex], model: Mat4, origin: Vec3, dir: Vec3) -> Option<f32> {
    surface_hit(vertices, model, origin, dir).map(|h| h.0)
}
pub fn surface_hit(
    vertices: &[Vertex],
    model: Mat4,
    origin: Vec3,
    dir: Vec3,
) -> Option<(f32, Vec3)> {
    let side = ((vertices.len() / 6) as f32).sqrt() as usize;
    if side == 0 || side * side * 6 != vertices.len() {
        return None;
    }
    let inv = model.inverse();
    let o = inv.transform_point3(origin);
    let d = inv.transform_vector3(dir);
    if !o.is_finite() || !d.is_finite() {
        return None;
    }
    let mut t = 0.0f32;
    let mut end = f32::INFINITY;
    for i in 0..3 {
        if d[i].abs() < 1e-9 {
            if o[i].abs() > 0.500001 {
                return None;
            }
        } else {
            let a = (-0.5 - o[i]) / d[i];
            let b = (0.5 - o[i]) / d[i];
            t = t.max(a.min(b));
            end = end.min(a.max(b));
        }
    }
    if end < t {
        return None;
    }
    let start = o + t * d;
    let n = side as f32;
    let cell = |p: f32| (((p + 0.5) * n).floor() as i32).clamp(0, side as i32 - 1);
    let (mut x, mut z) = (cell(start.x), cell(start.z));
    let step = |i: usize, c: i32| {
        if d[i].abs() < 1e-9 {
            return (0, f32::INFINITY, f32::INFINITY);
        }
        let sign = if d[i] > 0. { 1 } else { -1 };
        let edge = if sign > 0 { c + 1 } else { c };
        (
            sign,
            (edge as f32 / n - 0.5 - o[i]) / d[i],
            1. / (n * d[i].abs()),
        )
    };
    let (sx, mut tx, dx) = step(0, x);
    let (sz, mut tz, dz) = step(2, z);
    for _ in 0..=2 * side {
        if x < 0 || z < 0 || x >= side as i32 || z >= side as i32 {
            break;
        }
        let i = 6 * (z as usize * side + x as usize);
        let hit = vertices[i..i + 6]
            .chunks_exact(3)
            .filter_map(|tri| intersect(tri, o, d).map(|t| (t, triangle_normal(tri))))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if hit.is_some() {
            return hit;
        }
        if tx.min(tz) > end {
            break;
        }
        if tx <= tz {
            x += sx;
            tx += dx
        } else {
            z += sz;
            tz += dz
        }
    }
    None
}

#[derive(Clone)]
pub(crate) struct Surface {
    pub id: Id,
    pub model: Mat4,
    pub mesh: Arc<[Vertex]>,
}
impl Surface {
    pub fn height(&self, p: Vec3) -> Option<f32> {
        let m = self.model;
        let top = m.w_axis.y + 0.5 * (m.x_axis.y.abs() + m.y_axis.y.abs() + m.z_axis.y.abs()) + 1.;
        ray_hit(&self.mesh, m, p.with_y(top), -Vec3::Y).map(|d| top - d)
    }
}

pub fn sample() -> Scene {
    let mut scene = Scene::default();
    let settings = Settings::default();
    let id = build(&mut scene, &settings, true).unwrap();
    let n = scene.get(id).unwrap();
    let surface = Surface {
        id,
        model: n.local_matrix(),
        mesh: n.mesh.clone().unwrap(),
    };
    let height = |x, z| surface.height(Vec3::new(x, 0., z)).unwrap_or(0.);
    for (i, [x, z]) in ROUTE.into_iter().enumerate() {
        let (kind, name, y, scale, color) = if i == 0 {
            (
                "Spawn",
                "Departure".to_string(),
                0.03,
                [1.55, 0.06, 1.55],
                0x2fcbb0,
            )
        } else if i == ROUTE.len() - 1 {
            (
                "Goal",
                "Mill entrance".to_string(),
                0.03,
                [2.0, 0.08, 2.0],
                0xfd6b3a,
            )
        } else {
            (
                "Pickup",
                format!("Sunstone {i}"),
                1.,
                [0.76, 1.16, 0.76],
                0xffb30c,
            )
        };
        let id = scene.insert(0, &name).unwrap();
        let n = scene.get_mut(id).unwrap();
        n.kind = kind.into();
        n.position = [x, height(x, z) + y, z];
        n.scale = scale;
        n.color = rgb(color);
    }
    dress(&mut scene, &height);
    scene
}
fn rgb(color: u32) -> [f32; 3] {
    [16, 8, 0].map(|k| ((color >> k) & 255u32) as f32 / 255.)
}

type V = [f32; 3];
fn piece(s: &mut Scene, p: Id, name: &str, kind: &str, pos: V, size: V, col: u32) -> Id {
    let id = s.insert(p, name).unwrap();
    let n = s.get_mut(id).unwrap();
    n.kind = kind.into();
    n.position = pos;
    n.scale = size;
    n.color = rgb(col);
    id
}
fn group(s: &mut Scene, p: Id, name: &str, pos: V) -> Id {
    piece(s, p, name, "Group", pos, [1.; 3], 0xffffff)
}
fn turn(s: &mut Scene, id: Id, rot: V) {
    s.get_mut(id).unwrap().rotation = rot
}
fn dress(s: &mut Scene, height: &impl Fn(f32, f32) -> f32) {
    const WOOD: u32 = 0x733e2d;
    const INK: u32 = 0x204760;
    const CREAM: u32 = 0xfff3cc;
    const RED: u32 = 0xe45534;
    const GOLD: u32 = 0xffbe33;
    let mill = group(s, 0, "The old windmill", [0., height(0., -12.5), -12.5]);
    turn(s, mill, [0., 16., 0.]);
    for (y, width, h, c) in [
        (0., 5., 1.4, 0x786057),
        (1.55, 4.6, 2.4, 0xffe2ae),
        (2.74, 4.8, 0.32, WOOD),
        (3.83, 3.95, 2.2, CREAM),
        (5.8, 3.54, 2.1, 0xfff0c8),
        (6.89, 4.21, 0.42, RED),
    ] {
        let id = piece(
            s,
            mill,
            "Tower",
            "Cylinder",
            [0., y, 0.],
            [width, h, width],
            c,
        );
        s.get_mut(id).unwrap().solid = true;
    }
    piece(
        s,
        mill,
        "Tile roof",
        "Cone",
        [0., 8.1, 0.],
        [4.4, 2.4, 4.4],
        RED,
    );
    piece(
        s,
        mill,
        "Roof trim",
        "Cylinder",
        [0., 7.03, 0.],
        [4.55, 0.12, 4.55],
        INK,
    );
    piece(
        s,
        mill,
        "Spire",
        "Cylinder",
        [0., 9.3, 0.],
        [0.13, 2., 0.13],
        WOOD,
    );
    piece(
        s,
        mill,
        "Pennant",
        "Cube",
        [0.69, 9.88, 0.],
        [1.34, 0.59, 0.045],
        GOLD,
    );
    piece(
        s,
        mill,
        "Door",
        "Cube",
        [0., 1., 2.28],
        [1.3, 2.55, 0.14],
        INK,
    );
    piece(s, mill, "Latch", "Sphere", [0.33, 1., 2.4], [0.14; 3], GOLD);
    for angle in [-100., -45., 0., 45., 100.] {
        let win = group(s, mill, "Window", [0.; 3]);
        turn(s, win, [0., angle, 0.]);
        piece(
            s,
            win,
            "Shutters",
            "Cube",
            [0., 4., 1.96],
            [0.99, 1.26, 0.13],
            RED,
        );
        piece(
            s,
            win,
            "Pane",
            "Cube",
            [0., 4., 2.04],
            [0.65, 1.1, 0.09],
            INK,
        );
        piece(
            s,
            win,
            "Sill",
            "Cube",
            [0., 3.41, 2.11],
            [0.88, 0.12, 0.26],
            CREAM,
        );
    }
    let hub = group(s, mill, "Rotor", [0., 6.45, 2.37]);
    for i in 0..4 {
        let sail = group(s, hub, "Sail", [0.; 3]);
        turn(s, sail, [0., 0., 32. + i as f32 * 90.]);
        piece(
            s,
            sail,
            "Spar",
            "Cube",
            [0., 2.34, 0.],
            [0.2, 4.8, 0.21],
            WOOD,
        );
        piece(
            s,
            sail,
            "Canvas",
            "Cube",
            [0.5, 3.12, 0.],
            [0.86, 3.25, 0.14],
            CREAM,
        );
        piece(
            s,
            sail,
            "Edge",
            "Cube",
            [0.95, 3.12, 0.],
            [0.09, 3.25, 0.15],
            WOOD,
        );
        piece(
            s,
            sail,
            "Painted tip",
            "Cube",
            [0.48, 4.38, 0.09],
            [0.87, 0.5, 0.055],
            0x229f9e,
        );
        for j in 0..6 {
            piece(
                s,
                sail,
                "Rib",
                "Cube",
                [0.5, 1.5 + j as f32 * 0.65, 0.095],
                [0.93, 0.06, 0.08],
                WOOD,
            );
        }
    }
    for (d, z, c) in [(1., 0.07, WOOD), (0.7, 0.29, GOLD), (0.3, 0.42, INK)] {
        let id = piece(s, hub, "Axle", "Cylinder", [0., 0., z], [d, 0.27, d], c);
        turn(s, id, [90., 0., 0.]);
    }
    let forest = group(s, 0, "Evergreens", [0.; 3]);
    let mut seq = 315u32;
    let mut random = || {
        seq = hash(seq.wrapping_add(1));
        (seq >> 8) as f32 / 16_777_216.
    };
    for i in 0..82 {
        let x = 37. * random() - 18.5;
        let z = random() * 28. - 18.8;
        if x.abs() < 8.7 && z > -14.0 || (x + z * 0.1).abs() < 4.9 || (z > 3. && x > 0. && x < 13.)
        {
            continue;
        }
        let h = 2.8 + random() * 4.65;
        let p = group(s, forest, "Spruce", [x, height(x, z), z]);
        let trunk = piece(
            s,
            p,
            "Trunk",
            "Cylinder",
            [0., h * 0.16, 0.],
            [h * 0.083, h * 0.48, h * 0.083],
            WOOD,
        );
        s.get_mut(trunk).unwrap().solid = true;
        let palette = match i % 7 {
            0 | 1 => [0xc36425, 0xe99127, 0xf9b446],
            2 | 3 => [0x10594b, 0x1c7662, 0x328e68],
            _ => [0x18454a, 0x216257, 0x338264],
        };
        for (j, c) in palette.iter().enumerate() {
            let r = h * (0.54 - 0.072 * j as f32);
            piece(
                s,
                p,
                "Boughs",
                "Cone",
                [0., h * (0.4 + 0.18 * j as f32), 0.],
                [r, h * 0.5, r],
                *c,
            );
        }
    }
    let fences = group(s, 0, "Chestnut fences", [0.; 3]);
    for (x, z, dx, dz) in [
        (-9., -5.6, 1.45, -0.43),
        (4., -9., 1.49, 0.37),
        (-8.6, 5.8, 0.4, -1.55),
        (4.5, 5.7, 1.42, -0.31),
    ] {
        let mut prev: Option<Vec3> = None;
        for i in 0..4 {
            let x = x + dx * i as f32;
            let z = z + dz * i as f32;
            let base = Vec3::new(x, height(x, z), z);
            let post = piece(
                s,
                fences,
                "Post",
                "Cube",
                (base + Vec3::Y * 0.45).to_array(),
                [0.21, 1.36, 0.21],
                WOOD,
            );
            s.get_mut(post).unwrap().solid = true;
            piece(
                s,
                fences,
                "Cap",
                "Cube",
                (base + Vec3::Y * 1.15).to_array(),
                [0.25, 0.12, 0.25],
                CREAM,
            );
            if let Some(a) = prev {
                let dir: Vec3 = base - a;
                let (rx, ry, rz) = glam::Quat::from_rotation_arc(Vec3::X, dir.normalize())
                    .to_euler(glam::EulerRot::XYZ);
                for y in [0.39, 0.85] {
                    let beam = piece(
                        s,
                        fences,
                        "Rail",
                        "Cube",
                        ((base + a) * 0.5 + Vec3::Y * y).to_array(),
                        [dir.length(), 0.14, 0.17],
                        0xb16a36,
                    );
                    turn(s, beam, [rx.to_degrees(), ry.to_degrees(), rz.to_degrees()]);
                }
            }
            prev = Some(base);
        }
    }
    let meadow = group(s, 0, "Wildflowers and granite", [0.; 3]);
    for i in 0..160 {
        let x = random() * 24. - 12.;
        let z = random() * 22. - 11.;
        let d = trail_distance(Vec2::new(x, z));
        if d < 1.25 {
            continue;
        }
        let y = height(x, z);
        if i % 5 == 0 && d > 2. {
            let size = random() * 0.96 + 0.3;
            piece(
                s,
                meadow,
                "Granite",
                "Sphere",
                [x, y, z],
                [1.65 * size, 1.19 * size, 1.32 * size],
                if i % 2 == 0 { 0x8b8684 } else { 0xa29e93 },
            );
        } else {
            let c = [0xfff7e0, 0xffaf11, 0xe9663e, 0xfbfae8][i % 4];
            for j in 0..3 {
                let x = x + j as f32 * 0.17;
                let z = z + (j % 2) as f32 * 0.22;
                let y = height(x, z);
                piece(
                    s,
                    meadow,
                    "Grass",
                    "Cone",
                    [x, y + 0.1, z],
                    [0.19, 0.44, 0.17],
                    0x457936,
                );
                piece(
                    s,
                    meadow,
                    "Bloom",
                    "Cube",
                    [x, y + 0.24, z],
                    [0.14, 0.12, 0.14],
                    c,
                );
            }
        }
    }
    let sky = group(s, 0, "Alpine skyline", [0.; 3]);
    piece(
        s,
        sky,
        "Reservoir",
        "Water",
        [0., -2.85, 0.],
        [250., 1., 250.],
        0x1c9ea9,
    );
    for i in 0..28 {
        let a = i as f32 * std::f32::consts::TAU / 28.;
        let r = 37. + random() * 15.;
        let x = r * a.cos();
        let z = r * a.sin();
        let h = random() * 15. + 10.;
        let w = random() * 13. + 16.;
        piece(
            s,
            sky,
            "Peak",
            "Cone",
            [x, h * 0.5 - 5., z],
            [w, h, w],
            [0x547d8b, 0x6298a3, 0x486977][i % 3],
        );
        piece(
            s,
            sky,
            "Snow",
            "Cone",
            [x, h * 0.88 - 4.9, z],
            [w * 0.248, h * 0.245, w * 0.248],
            0xf1f8ff,
        );
        piece(
            s,
            sky,
            "Foothill",
            "Sphere",
            [x * 0.83, -1., z * 0.83],
            [w * 1.15, 15., w * 1.14],
            0x427f70,
        );
    }
    for [x, y, z] in [
        [-18., 14., -27.],
        [8., 16., -37.],
        [24., 12., -22.],
        [-28., 12., -5.],
    ] {
        for (shift, scale) in [(-3., 5.), (0., 7.), (4., 5.4)] {
            piece(
                s,
                sky,
                "Cloud",
                "Sphere",
                [x + shift, y, z],
                [scale, scale * 0.37, scale * 0.69],
                0xf6f9ff,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{Game, Input};
    #[test]
    fn deterministic_grid_roundtrip_and_picking() {
        let mut s = Scene::default();
        let id = generate(&mut s, &Settings::default()).unwrap();
        let n = s.get(id).unwrap();
        let mesh = n.mesh.as_ref().unwrap();
        assert_eq!(mesh.len(), 48 * 48 * 6);
        assert_eq!(Scene::decode(&s.try_encode().unwrap()).unwrap(), s);
        let m = n.local_matrix();
        for origin in [
            Vec3::new(0., 14., 0.),
            Vec3::new(10., 8., 15.),
            Vec3::new(-33., 12., 7.),
        ] {
            let hit = ray_hit(mesh, m, origin, -origin.normalize()).unwrap();
            assert!((hit - origin.length()).abs() < 0.01);
        }
        assert!(ray_hit(mesh, m, Vec3::new(30., 0., 0.), -Vec3::Y).is_none());
        let mut t = Scene::default();
        generate(&mut t, &Settings::default()).unwrap();
        assert_eq!(s, t);
    }
    #[test]
    fn traverse_hills_jump_and_return_to_ground() {
        let mut s = Scene::default();
        let id = generate(&mut s, &Settings::default()).unwrap();
        let n = s.get(id).unwrap();
        let surface = Surface {
            id,
            model: n.local_matrix(),
            mesh: n.mesh.clone().unwrap(),
        };
        let mut g = Game::new(&s);
        for i in 0..180 {
            g.tick(Input {
                movement: [1., 0.],
                jump: i == 45,
                yaw: 0.,
            });
            let gap = g.player.y - surface.height(g.player).unwrap();
            assert!(gap >= -0.001);
            if i == 65 {
                assert!(gap > 0.8)
            }
            if i < 45 || i > 114 {
                assert!(g.grounded() && gap.abs() < 0.001, "tick {i}, {gap}")
            }
        }
        assert!(g.player.x > 15.);
    }
    #[test]
    fn ridge_route_completes_on_foot() {
        let s = sample();
        let mut g = Game::new(&s);
        assert_eq!(g.total, 5);
        for [x, z] in ROUTE {
            for _ in 0..160 {
                let d = Vec2::new(x - g.player.x, z - g.player.z);
                if g.won || d.length() < 0.13 {
                    break;
                }
                g.tick(Input {
                    movement: [2. * d.x, -2. * d.y],
                    ..Input::default()
                });
            }
        }
        assert!(
            g.won && g.collected == 5,
            "collected {} at {}",
            g.collected,
            g.player
        );
    }
}
