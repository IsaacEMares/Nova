//! Stateless, deterministic animation. Poses are evaluated in node space so
//! transforms, parents and script changes apply to the whole effect. The
//! renderer supplies the clock, including a frozen play clock when paused.
use crate::{mesh::Batch, Id, Node};
use glam::{Mat4, Quat, Vec3};
use std::f32::consts::{PI, TAU};

pub const KINDS: &[&str] = &["Sparkles", "Fountain", "Fire", "Spinner", "Bobbing"];
const LIMIT: usize = 1536;

pub fn hint(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "Sparkles" => "Twinkling stars. Scale X and Z spread the cloud.",
        "Fountain" => "Arcing droplets. Rotate to aim, scale Y for height.",
        "Fire" => "Flames and rising embers. Color tints the flame.",
        "Spinner" => "Spins a box around local Y. Its collider stays fixed.",
        "Bobbing" => "A floating diamond. Scale Y changes the travel.",
        _ => return None,
    })
}

// Stable per-node and per-particle seeds. No simulation allocations or
// mutable RNG state, so restarting produces the same effect.
fn random(mut x: u32) -> f32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^= x >> 16;
    (x >> 8) as f32 / 16_777_216.
}

pub fn emit(batch: &mut Batch, node: &Node, id: Id, model: Mat4, t: f32) -> bool {
    let kind = node.kind.as_str();
    let amount = match kind {
        "Sparkles" => 16,
        "Fountain" => 40,
        "Fire" => 24,
        "Spinner" | "Bobbing" => 1,
        _ => return false,
    };
    if batch.effects_count >= LIMIT {
        return true;
    }
    let tint = Vec3::from(node.color);
    let seed = (id as u32) ^ ((id >> 32) as u32).rotate_left(13);
    let phase = random(seed);
    let mut draw = |shape, offset, rotation, size, color: Vec3, mode| {
        if batch.effects_count >= LIMIT {
            return;
        }
        let local = Mat4::from_scale_rotation_translation(size, rotation, offset);
        batch.add(shape, model * local, color.to_array(), mode);
        batch.effects_count += 1;
    };
    for i in 0..amount {
        let key = seed.wrapping_mul(0x9e3779b9).wrapping_add(i * 3);
        let a = random(key);
        let b = random(key.wrapping_add(1));
        let c = random(key.wrapping_add(2));
        let age = |rate: f32| (t * rate + phase + i as f32 / amount as f32).rem_euclid(1.);
        match kind {
            "Sparkles" => {
                let u = age(0.5 + 0.25 * b);
                let (sin, cos) = (TAU * a + t * 0.52).sin_cos();
                let radius = 0.78 * c.sqrt();
                let center = Vec3::new(radius * cos, 1.38 * u - 0.24, radius * sin);
                let size = (PI * u).sin().powi(2) * (0.12 + 0.16 * a);
                if size < 0.012 {
                    continue;
                }
                let rot = Quat::from_rotation_y(t * 0.92 + TAU * b);
                let rgb = tint.lerp(Vec3::ONE, 0.48 * c);
                draw(5, center, rot, Vec3::new(0.31, 1., 0.31) * size, rgb, 2.);
                if size > 0.10 {
                    draw(5, center, rot, Vec3::new(0.79, 0.19, 0.19) * size, rgb, 2.);
                }
            }
            "Fountain" => {
                // Five streams with constant horizontal speed and downward
                // acceleration. Stretch each drop along its trajectory.
                let u = age(0.92);
                let angle = (i % 5) as f32 * TAU / 5. + phase * TAU + 0.1 * (a - 0.5);
                let (sin, cos) = angle.sin_cos();
                let radial = Vec3::new(cos, 0., sin) * (0.82 + 0.48 * b);
                let rise = 5.2 + 0.7 * c;
                let center = radial * u + Vec3::Y * (rise * u * (1. - u));
                let tangent = radial + Vec3::Y * (rise * (1. - 2. * u));
                let rot = Quat::from_rotation_arc(Vec3::Y, tangent.normalize());
                let width = 0.067 + 0.053 * a;
                let size = Vec3::new(width, 0.11 + 0.074 * tangent.length(), width);
                draw(5, center, rot, size, tint.lerp(Vec3::ONE, 0.45 * c), 0.);
            }
            "Fire" => {
                let u = age(0.85 + 0.58 * c);
                let (sin, cos) = (a * TAU).sin_cos();
                let radial = Vec3::new(cos, 0., sin);
                if i < 17 {
                    let height = 0.9 + 0.53 * b;
                    let center = radial * (0.34 * c.sqrt() * (1. - u))
                        + Vec3::new(0.13 * (t * 5. + u * 3.).sin() * u, u * height, 0.);
                    let taper = (1. - u) * (0.55 + 0.45 * b);
                    let size = Vec3::new(0.42, 1.07, 0.42) * taper;
                    if taper < 0.025 {
                        continue;
                    }
                    let color = tint.lerp(Vec3::ONE, 0.56 * (1. - u).powi(2));
                    draw(
                        5,
                        center,
                        Quat::from_rotation_z(0.23 * (t * 4. + a * TAU).sin()),
                        size,
                        color,
                        2.,
                    );
                } else {
                    let center = radial * (0.12 + u * 0.46) + Vec3::Y * (0.45 + u * 1.56);
                    let size = Vec3::new(0.042, 0.12, 0.042) * (1. - u * 0.89);
                    draw(
                        5,
                        center,
                        Quat::IDENTITY,
                        size,
                        tint.lerp(Vec3::ONE, 0.29),
                        2.,
                    );
                }
            }
            "Spinner" => draw(
                0,
                Vec3::ZERO,
                Quat::from_rotation_y(t * PI * 0.5),
                Vec3::ONE,
                tint,
                0.,
            ),
            "Bobbing" => {
                let center = Vec3::Y * (0.28 * (t * 2.6 + phase * TAU).sin());
                draw(
                    5,
                    center,
                    Quat::from_rotation_y(t * 1.3),
                    Vec3::ONE,
                    tint,
                    2.,
                );
            }
            _ => unreachable!(),
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effects_are_repeatable_and_directional() {
        for &kind in KINDS {
            let node = Node {
                kind: kind.into(),
                ..Default::default()
            };
            let pose = Mat4::from_rotation_translation(
                Quat::from_rotation_z(-PI / 2.),
                Vec3::new(3., 4., 5.),
            );
            let sample = |t| {
                let mut batch = Batch::default();
                assert!(emit(&mut batch, &node, 7, pose, t));
                assert!(batch.effects_count > 0);
                assert_eq!(
                    batch.effects_count,
                    batch.sets.iter().map(Vec::len).sum::<usize>()
                );
                for item in batch.sets.iter().flatten() {
                    assert!(item.iter().all(|v| v.is_finite()));
                    if kind == "Fountain" {
                        assert!(item[12] >= 2.99)
                    }
                }
                batch.sets
            };
            assert_eq!(sample(0.8), sample(0.8));
            assert_ne!(sample(0.8), sample(1.1));
            assert!(hint(kind).is_some());
        }
    }

    #[test]
    fn cap_is_per_batch_and_unrelated_kinds_fall_through() {
        let mut batch = Batch::default();
        let mut node = Node {
            kind: "Sparkles".into(),
            ..Default::default()
        };
        for id in 1..120 {
            assert!(emit(&mut batch, &node, id, Mat4::IDENTITY, 0.8));
        }
        assert_eq!(batch.effects_count, LIMIT);
        node.kind = "Cube".into();
        assert!(!emit(&mut batch, &node, 120, Mat4::IDENTITY, 0.8));
    }
}
