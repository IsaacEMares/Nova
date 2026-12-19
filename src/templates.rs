//! Small, fully editable examples. No downloaded or external assets.
use crate::{Id, Scene};
use std::sync::Arc;
type V = [f32; 3];
pub fn surface(style: usize) -> Arc<[u8]> {
    let mut pixels = Vec::with_capacity(256 * 256 * 4);
    for y in 0..256u32 {
        for x in 0..256u32 {
            let seed = (x * 371 + y * 1234567).wrapping_mul(2654435761);
            let noise = ((seed >> 28) as i16) - 8;
            let (col, brightness): ([i16; 3], i16) = match style {
                0 => {
                    let x = (x + (y / 32 % 2) * 16) % 32;
                    let y = y % 32;
                    (
                        [186, 209, 213],
                        if x < 2 || y < 2 {
                            -61
                        } else if x == 2 || y == 2 {
                            21
                        } else {
                            noise
                        },
                    )
                }
                1 => {
                    let yf = y as f32 + 2.2 * (x as f32 * 0.07 + y as f32 * 0.2).sin();
                    let b = (yf * 1.25).sin() * 9. + (yf * 0.32).sin() * 13.;
                    (
                        [198, 137, 88],
                        if y % 32 < 2 || ((x + (y / 32) * 41) % 128) < 2 {
                            -67
                        } else {
                            noise + b as i16
                        },
                    )
                }
                2 => {
                    let w = (x + (y / 32 % 2) * 32) % 64;
                    ([203, 102, 78], if y % 32 < 3 || w < 3 { 65 } else { noise })
                }
                _ => {
                    let c = if (x / 32 + y / 32) % 2 == 0 { 218 } else { 157 };
                    ([c, c, c], noise / 4)
                }
            };
            for k in col {
                pixels.push((k + brightness).clamp(0, 255) as u8)
            }
            pixels.push(255);
        }
    }
    pixels.into()
}
fn object(s: &mut Scene, parent: Id, name: &str, k: &str, p: V, size: V, col: u32) -> Id {
    let id = s.insert(parent, name).unwrap();
    let n = s.get_mut(id).unwrap();
    n.kind = k.into();
    n.scale = size;
    n.position = p;
    n.color = [16, 8, 0].map(|shift| ((col >> shift) & 255_u32) as f32 / 255.);
    id
}
pub fn relay(physics: bool) -> Scene {
    let mut s = Scene::default();
    let cool = 0x1c425b;
    let mint = 0x22deb8;
    let orange = 0xff7939;
    let bone = 0xfff1cc;
    let root = object(&mut s, 0, "Sky station", "Group", [0.; 3], [1.; 3], bone);
    let g = object(
        &mut s,
        root,
        "Ground",
        "Cube",
        [0., -0.27, 0.],
        [12., 0.54, 18.],
        0xffffff,
    );
    {
        let n = s.get_mut(g).unwrap();
        n.solid = true;
        n.texture = Some(surface(0));
        n.tiling = 2.;
    }
    object(
        &mut s,
        root,
        "Pontoon",
        "Cube",
        [0., -0.86, 0.],
        [11.6, 0.83, 17.6],
        cool,
    );
    object(
        &mut s,
        root,
        "Hull stripe",
        "Cube",
        [0., -0.61, 0.],
        [11.85, 0.18, 17.88],
        orange,
    );
    for sign in [-1., 1.] {
        object(
            &mut s,
            root,
            "Edge",
            "Cube",
            [sign * 5.85, 0.02, 0.],
            [0.28, 0.09, 18.],
            cool,
        );
        object(
            &mut s,
            root,
            "Track",
            "Cube",
            [sign * 1.32, 0.015, 0.],
            [0.12, 0.03, 15.5],
            orange,
        );
        for j in -3..=3 {
            object(
                &mut s,
                root,
                "Signal strip",
                "Cube",
                [sign * 5.85, 0.08, j as f32 * 2.5],
                [0.21, 0.05, 1.7],
                mint,
            );
        }
        for z in [-8.4, 8.4] {
            for (h, d, c) in [
                (-0.62, 2.55, cool),
                (-0.13, 2.32, orange),
                (0.13, 2.06, bone),
                (0.28, 1.72, cool),
                (0.33, 1.33, mint),
            ] {
                object(
                    &mut s,
                    root,
                    "Thruster",
                    "Cylinder",
                    [sign * 5.3, h, z],
                    [d, if h < 0. { 0.94 } else { 0.18 }, d],
                    c,
                );
            }
        }
    }
    object(
        &mut s,
        0,
        "Player start",
        "Spawn",
        [0., 0.02, 6.],
        [1.8, 0.035, 1.8],
        mint,
    );
    object(
        &mut s,
        0,
        "Finish",
        "Goal",
        [0., 0.035, -6.],
        [2.8, 0.07, 2.8],
        orange,
    );
    for side in [-1., 1.] {
        let id = object(
            &mut s,
            root,
            "Gate beam",
            "Cube",
            [side * 1.95, 2., -6.],
            [0.48, 4., 0.56],
            cool,
        );
        s.get_mut(id).unwrap().solid = true;
        object(
            &mut s,
            root,
            "Gate light",
            "Cube",
            [side * 1.95, 2.46, -5.7],
            [0.19, 2.46, 0.11],
            mint,
        );
        object(
            &mut s,
            root,
            "Foot",
            "Cube",
            [side * 1.95, 0.48, -6.],
            [0.76, 0.96, 0.89],
            orange,
        );
    }
    object(
        &mut s,
        root,
        "Arch",
        "Cube",
        [0., 4.02, -6.],
        [4.4, 0.54, 0.64],
        cool,
    );
    object(
        &mut s,
        root,
        "Cap",
        "Cube",
        [0., 4.38, -6.],
        [4.58, 0.18, 0.76],
        bone,
    );
    for i in -2..=2 {
        object(
            &mut s,
            root,
            "Signal",
            "Cube",
            [i as f32 * 0.42, 4., -5.665],
            [0.29, 0.23, 0.06],
            mint,
        );
    }
    object(
        &mut s,
        root,
        "Sunlamp",
        "PointLight",
        [0., 2.25, -5.85],
        [1.1; 3],
        mint,
    );
    object(
        &mut s,
        root,
        "Rotor base",
        "Cylinder",
        [0., 0.06, 0.],
        [2.4, 0.12, 2.4],
        cool,
    );
    object(
        &mut s,
        root,
        "Rotor ring",
        "Cylinder",
        [0., 0.13, 0.],
        [1.95, 0.03, 1.95],
        mint,
    );
    let cube = object(&mut s, 0, "Cube", "Cube", [0., 1., 0.], [1.06; 3], orange);
    s.get_mut(cube).unwrap().metallic = 0.29;
    for side in [-1., 1.] {
        for shift in [-0.33, 0.33] {
            object(
                &mut s,
                cube,
                "Switch band",
                "Cube",
                [0., shift, side * 0.51],
                [0.89, 0.082, 0.05],
                bone,
            );
            object(
                &mut s,
                cube,
                "Switch band",
                "Cube",
                [side * 0.51, shift, 0.],
                [0.05, 0.082, 0.89],
                bone,
            );
        }
    }
    if physics {
        for z in 0..2 {
            for i in 0..3 {
                for j in 0..3 {
                    let id = object(
                        &mut s,
                        0,
                        &format!("Crate {}-{}-{}", i, j, z),
                        "RigidBody",
                        [
                            2.7 + i as f32 * 1.04,
                            1.9 + 1.28 * j as f32,
                            1.3 - z as f32 * 1.05,
                        ],
                        [0.96; 3],
                        [mint, orange, bone][(i + j + z) % 3],
                    );
                    s.get_mut(id).unwrap().solid = true;
                }
            }
        }
    }
    for x in [-1., 1.] {
        object(
            &mut s,
            root,
            "Gate motes",
            "Sparkles",
            [x * 1.82, 1.95, -6.0],
            [0.41, 2.65, 0.41],
            mint,
        );
    }
    let back = object(&mut s, 0, "Archipelago", "Group", [0.; 3], [1.; 3], bone);
    object(
        &mut s,
        back,
        "Sea",
        "Water",
        [0., -8.4, 0.],
        [300., 0.5, 300.],
        0x198ea7,
    );
    for i in 0..19 {
        let a = i as f32 * 2.4;
        let (x, z) = (a.cos(), a.sin());
        let d = 25. + (i * 37 % 31) as f32;
        let h = 4. + (i * 23 % 12) as f32;
        object(
            &mut s,
            back,
            "Spire",
            "Cone",
            [d * x, -8. + h / 2., d * z],
            [12., h, 12.],
            0x508499,
        );
        object(
            &mut s,
            back,
            "Summit",
            "Cone",
            [d * x, -8. + h * 0.91, d * z],
            [2.44, h * 0.2, 2.44],
            0xfffaf0,
        );
        for j in 0..3 {
            object(
                &mut s,
                back,
                "Cloud",
                "Sphere",
                [
                    x * (d + 5.) + j as f32 * 3.,
                    6. + (i % 7) as f32 + if j == 1 { 0.95 } else { 0. },
                    z * (d + 5.),
                ],
                [8., 2.6, 4.],
                0xfaffff,
            );
        }
    }
    s
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn textured_scene_roundtrip() {
        let mut s = relay(false);
        let ground = s.iter().find(|(_, n)| n.name == "Ground").unwrap().0;
        let d = s.duplicate_subtree(ground).unwrap();
        let loaded = Scene::decode(&s.try_encode().unwrap()).unwrap();
        assert_eq!(loaded, s);
        assert!(Arc::ptr_eq(
            loaded.get(ground).unwrap().texture.as_ref().unwrap(),
            loaded.get(d).unwrap().texture.as_ref().unwrap()
        ));
    }
    #[test]
    fn lab_bakes() {
        let s = relay(true);
        assert_eq!(s.iter().filter(|(_, n)| n.kind == "RigidBody").count(), 18);
        assert!(s.bake().is_ok());
    }
}
