use crate::game::Game;
use crate::{Id, Scene};
use glam::{Mat4, Quat, Vec3};
use std::f32::consts::{PI, TAU};

pub type Vertex = [f32; 6];
pub type Model = std::sync::Arc<[Vertex]>;
pub type Instance = [f32; 24];
#[derive(Default)]
pub struct Batch {
    pub sets: [Vec<Instance>; 8],
    pub lights: Vec<[f32; 8]>,
    pub counts: [u32; 8],
    pub textures: Vec<std::sync::Arc<[u8]>>,
    shadow_only: [Vec<Instance>; 8],
    pub visible: usize,
    pub effects_count: usize,
    pub sky: crate::lighting::Light,
    pub models: std::collections::HashMap<usize, (Model, Vec<Instance>)>,
}

fn tri(v: &mut Vec<Vertex>, a: Vec3, b: Vec3, c: Vec3) {
    let mut n = (b - a).cross(c - a).normalize_or_zero();
    if n.dot(a) < 0.0 {
        n = -n
    }
    for p in [a, b, c] {
        v.push([p.x, p.y, p.z, n.x, n.y, n.z]);
    }
}
fn quad(v: &mut Vec<Vertex>, a: Vec3, b: Vec3, c: Vec3, d: Vec3) {
    tri(v, a, b, c);
    tri(v, a, c, d)
}
pub fn mesh(k: usize) -> Vec<Vertex> {
    let mut v = Vec::new();
    let [x, y, z] = [Vec3::X, Vec3::Y, Vec3::Z].map(|a| a * 0.5);
    match k {
        0 => {
            for (a, b, c) in [(x, y, z), (y, z, x), (z, x, y)] {
                for d in [a, -a] {
                    quad(&mut v, d + b + c, d + b - c, d - b - c, d - b + c)
                }
            }
        }
        1 | 2 | 5 | 6 => {
            let sides = if k == 5 {
                5
            } else if k == 6 {
                8
            } else {
                18
            };
            for i in 0..sides {
                let p = |j| {
                    let t = TAU * j as f32 / sides as f32;
                    x * t.cos() + z * t.sin()
                };
                let (a, b) = (p(i), p(i + 1));
                if k == 5 {
                    tri(&mut v, a, b, y);
                    tri(&mut v, a, b, -y);
                    continue;
                }
                tri(&mut v, -y, a - y, b - y);
                if k == 1 || k == 6 {
                    quad(&mut v, a - y, b - y, b + y, a + y);
                    tri(&mut v, y, a + y, b + y)
                } else {
                    tri(&mut v, y, a - y, b - y)
                }
            }
        }
        3 | 7 => {
            let (u, h) = if k == 7 { (6, 4) } else { (12, 8) };
            for i in 0..u {
                for j in 0..h {
                    let p = |a: usize, b: usize| {
                        let t = a as f32 * TAU / u as f32;
                        let r = (b as f32 / h as f32 - 0.5) * PI;
                        (x * t.cos() + z * t.sin()) * r.cos() + y * r.sin()
                    };
                    quad(&mut v, p(i, j), p(i + 1, j), p(i + 1, j + 1), p(i, j + 1))
                }
            }
        }
        _ => {
            for s in [z, -z] {
                tri(&mut v, s - x - y, s + x - y, s + y)
            }
            for a in [x, -x] {
                quad(&mut v, y - z, y + z, a - y + z, a - y - z)
            }
            quad(&mut v, x - y + z, x - y - z, -x - y - z, -x - y + z);
        }
    }
    v
}
pub fn shape(k: &str) -> usize {
    match k {
        "Cylinder" | "Spawn" | "Goal" => 1,
        "Cone" => 2,
        "Sphere" => 3,
        "Roof" => 4,
        "Pickup" => 5,
        _ => 0,
    }
}

impl Batch {
    pub fn add(&mut self, k: usize, m: Mat4, c: [f32; 3], mode: f32) {
        let mut a = [0.; 24];
        a[..16].copy_from_slice(&m.to_cols_array());
        a[16..19].copy_from_slice(&c);
        a[19] = mode;
        a[20] = 0.75;
        self.sets[k].push(a);
    }
    pub fn gather(
        &mut self,
        s: &Scene,
        matrices: impl Iterator<Item = (Id, Mat4)>,
        selected: Id,
        t: f32,
        vp: Mat4,
    ) {
        self.visible = 0;
        self.effects_count = 0;
        self.sky = Default::default();
        let mut has_sky = false;
        self.lights.clear();
        self.textures.clear();
        // Keep layer numbers independent of the current camera frustum.
        for (_, node) in s.iter() {
            if let Some(map) = &node.texture {
                if !self.textures.iter().any(|v| std::sync::Arc::ptr_eq(v, map)) {
                    self.textures.push(map.clone())
                }
            }
        }
        self.models.clear();
        for v in &mut self.shadow_only {
            v.clear()
        }
        for set in &mut self.sets {
            set.clear()
        }
        let r = vp.transpose();
        let [a, b, c, d] = [r.x_axis, r.y_axis, r.z_axis, r.w_axis];
        let planes = [d + a, d - a, d + b, d - b, c, d - c].map(|q| q / q.truncate().length());
        for (id, mut m) in matrices {
            let Ok(node) = s.get(id) else { continue };
            let kind = node.kind.as_str();
            if kind == "Environment" {
                if !has_sky {
                    self.sky = crate::lighting::Light::from(node);
                    has_sky = true;
                }
                continue;
            }
            if kind == "Group" {
                continue;
            }
            if kind == "PointLight" {
                if self.lights.len() < 8 {
                    let pos = m.w_axis;
                    let c = node.color;
                    self.lights.push([
                        pos.x,
                        pos.y,
                        pos.z,
                        5. * m.x_axis.length(),
                        c[0],
                        c[1],
                        c[2],
                        1.,
                    ]);
                }
                let mut b = Mat4::from_scale(Vec3::splat(0.2));
                b.w_axis = m.w_axis;
                self.add(3, b, node.color, 2.);
                self.visible += 1;
                continue;
            }
            if kind == "Pickup" {
                m.w_axis.y += 0.13 * (t * 2.7 + id as f32).sin();
                m *= Mat4::from_rotation_y(t * 1.5);
            }
            let effect = crate::effects::KINDS.contains(&kind);
            let radius = if effect { 2.5 } else { 0.5 }
                * (m.x_axis.length() + m.y_axis.length() + m.z_axis.length());
            let outside = planes.iter().any(|p| p.dot(m.w_axis) < -radius);
            // Near off-camera geometry can still cast shadows into view.
            if outside && m.w_axis.truncate().length() > radius + 29.0 {
                continue;
            }
            if !outside {
                self.visible += 1;
            }
            if effect && crate::effects::emit(self, node, id, m, t) {
                continue;
            }
            let mode = if selected == id {
                3.
            } else if kind == "Water" {
                1.
            } else if kind == "Pickup" || kind == "Goal" {
                2.
            } else {
                0.
            };
            let mut k = shape(kind);
            // Switch small projected spheres and cylinders to cheaper versions.
            if radius < 0.043 * d.dot(m.w_axis) {
                k = match k {
                    1 => 6,
                    3 => 7,
                    _ => k,
                };
            }
            self.add(k, m, node.color, mode);
            let a = self.sets[k].last_mut().unwrap();
            a[20] = node.roughness;
            a[21] = node.metallic;
            if let Some(t) = &node.texture {
                let slot = self
                    .textures
                    .iter()
                    .position(|v| std::sync::Arc::ptr_eq(v, t))
                    .unwrap_or_else(|| {
                        self.textures.push(t.clone());
                        self.textures.len() - 1
                    });
                a[22] = (slot + 1) as f32;
                a[23] = if kind == "Terrain" {
                    -node.tiling
                } else {
                    node.tiling
                };
            }
            if let Some(mesh) = node
                .mesh
                .as_ref()
                .filter(|_| matches!(kind, "Mesh" | "Terrain"))
            {
                let key = mesh.as_ptr() as usize;
                let item = self.sets[k].pop().unwrap();
                self.models
                    .entry(key)
                    .or_insert_with(|| (mesh.clone(), Vec::new()))
                    .1
                    .push(item);
            } else if outside {
                self.shadow_only[k].push(self.sets[k].pop().unwrap());
            }
        }
    }
    pub fn finish(&mut self) {
        for k in 0..8 {
            self.counts[k] = self.sets[k].len() as u32;
            self.sets[k].append(&mut self.shadow_only[k]);
        }
    }
    pub fn avatar(&mut self, g: &Game, phase: f32, heading: f32) {
        let root = Mat4::from_rotation_translation(Quat::from_rotation_y(-heading), g.player);
        let mut part = |k, center: [f32; 3], size: [f32; 3], color: [f32; 3]| {
            self.add(
                k,
                root * Mat4::from_scale_rotation_translation(
                    size.into(),
                    Quat::IDENTITY,
                    center.into(),
                ),
                color,
                0.,
            )
        };
        let navy = [0.095, 0.17, 0.26];
        let gold = [1., 0.67, 0.12];
        let face = [0.98, 0.72, 0.49];
        part(0, [0., 0.77, 0.], [0.62, 0.61, 0.41], gold);
        part(0, [0., 1.29, 0.], [0.51, 0.48, 0.49], face);
        part(0, [0., 1.35, 0.21], [0.52, 0.26, 0.1], navy);
        part(1, [0., 1.51, 0.], [0.76, 0.09, 0.76], gold);
        part(1, [0., 1.605, 0.], [0.62, 0.14, 0.62], gold);
        part(0, [0., 1.08, 0.], [0.64, 0.13, 0.5], [0.95, 0.26, 0.12]);
        part(0, [0., 0.79, 0.241], [0.42, 0.45, 0.12], navy);
        part(0, [0., 0.88, 0.31], [0.24, 0.06, 0.02], [1., 0.87, 0.64]);
        for s in [-1., 1.] {
            let step = if g.grounded() { phase * s } else { 0.85 * s };
            part(0, [s * 0.146, 0.32, step * 0.11], [0.25, 0.43, 0.28], navy);
            part(
                0,
                [s * 0.146, 0.095 + step.max(0.) * 0.095, step * 0.14 - 0.03],
                [0.26, 0.19, 0.35],
                [0.21, 0.13, 0.096],
            );
            part(0, [s * 0.37, 0.8, -step * 0.128], [0.17, 0.42, 0.25], gold);
            part(0, [s * 0.37, 0.55, -step * 0.128], [0.16, 0.16, 0.2], face);
            part(0, [s * 0.113, 1.32, -0.248], [0.052, 0.072, 0.02], navy);
        }
    }
}
