//! Procedural set dressing for the harbor. Everything the player sees is
//! ordinary editable scene data, including the light, piers and boats.
use crate::{Id, Scene};
type V = [f32; 3];
type Paint = u32;
const O: V = [0.; 3];
const CREAM: Paint = 0xfff3d8;
const WHITE: Paint = 0xfffcf1;
const NAVY: Paint = 0x203a50;
const CORAL: Paint = 0xe64b3d;
const GOLD: Paint = 0xffae29;
const PLANK: Paint = 0xab653c;
const DARK: Paint = 0x673d31;
const MINT: Paint = 0x45b8a7;
const PINE: Paint = 0x186456;

#[derive(Default)]
struct Set(Scene);

impl Set {
    fn shape(&mut self, parent: Id, name: &str, kind: &str, pos: V, scale: V, color: Paint) -> Id {
        let id = self.0.insert(parent, name).expect("valid built-in scene");
        let n = self.0.get_mut(id).unwrap();
        n.kind = kind.into();
        n.color = [16, 8, 0].map(|s| ((color >> s) & 255u32) as f32 / 255.);
        n.position = pos;
        n.scale = scale;
        n.solid = false;
        id
    }
    fn turn(&mut self, id: Id, r: V) {
        self.0.get_mut(id).unwrap().rotation = r;
    }
    fn solid(&mut self, id: Id) {
        self.0.get_mut(id).unwrap().solid = true;
    }
    fn group(&mut self, p: Id, n: &str, t: V) -> Id {
        self.shape(p, n, "Group", t, [1.; 3], CREAM)
    }
    fn block(&mut self, p: Id, n: &str, t: V, s: V, color: Paint) -> Id {
        self.shape(p, n, "Cube", t, s, color)
    }
    fn round(&mut self, p: Id, n: &str, t: V, s: V, color: Paint) -> Id {
        self.shape(p, n, "Sphere", t, s, color)
    }
    fn drum(&mut self, p: Id, n: &str, t: V, d: f32, h: f32, color: Paint) -> Id {
        self.shape(p, n, "Cylinder", t, [d, h, d], color)
    }

    fn markers(&mut self) {
        let p = self.group(0, "Beacon run", O);
        self.shape(
            p,
            "Landing pad",
            "Spawn",
            [0., 0.02, 7.],
            [1.55, 0.03, 1.55],
            0x2ecfb6,
        );
        self.shape(
            p,
            "Beacon pad",
            "Goal",
            [0., 0.02, -7.],
            [1.95, 0.03, 1.95],
            0xff7633,
        );
        for (i, [x, y, z]) in [
            [-6., 0.95, 2.5],
            [5.5, 0.95, 2.5],
            [0., 0.95, 0.],
            [-5.5, 0.95, -4.],
            [5.5, 1.95, -4.],
        ]
        .into_iter()
        .enumerate()
        {
            self.shape(
                p,
                &format!("Crystal {}", i + 1),
                "Pickup",
                [x, y, z],
                [0.73, 1.13, 0.73],
                0xffc021,
            );
        }
    }
    fn piling(&mut self, p: Id, x: f32, z: f32) {
        self.drum(p, "Piling", [x, -0.22, z], 0.31, 1.75, DARK);
        self.drum(p, "Rope", [x, 0.39, z], 0.35, 0.13, 0xe9cc98);
        self.drum(p, "End grain", [x, 0.66, z], 0.27, 0.024, 0xc28a5e);
    }
    fn piers(&mut self) {
        let p = self.group(0, "Timber piers", O);
        let main = self.group(p, "Promenade", O);
        let deck = self.block(
            main,
            "Foundation",
            [0., -0.17, 0.45],
            [3.2, 0.34, 17.1],
            DARK,
        );
        self.solid(deck);
        let wood = [
            0xdfa66c, 0xe8b679, 0xdc9a63, 0xe2ab6e, 0xf0bc80, 0xe7a874, 0xda9a62,
        ];
        for i in 0..38 {
            self.block(
                main,
                "Deck board",
                [0., -0.009, 8.775 - i as f32 * 0.45],
                [3.24, 0.048, 0.425],
                wood[(i * 3) % 7],
            );
        }
        for d in [-1., 1.] {
            for z in [8.82, 6., 4., 1., -2.55, -5.46, -7.86] {
                self.piling(main, d * 1.58, z);
            }
            for (z, length) in [(6.43, 4.8), (-0.775, 3.5), (-6.65, 2.42)] {
                self.block(
                    main,
                    "Outer beam",
                    [d * 1.58, -0.23, z],
                    [0.22, 0.35, length],
                    PLANK,
                );
            }
        }
        for (label, z) in [("South arm", 2.5), ("North arm", -4.)] {
            let arm = self.group(p, label, [0., 0., z]);
            for (x, len) in [(-4.3, 5.4), (4.05, 4.9)] {
                let deck = self.block(
                    arm,
                    "Foundation",
                    [x, -0.17, 0.],
                    [len, 0.34, 2.6],
                    0x79452d,
                );
                self.solid(deck);
                let count = if x < 0. { 12 } else { 11 };
                let step = len / count as f32;
                for i in 0..count {
                    let px = x - len * 0.5 + (i as f32 + 0.5) * step;
                    self.block(
                        arm,
                        "Deck board",
                        [px, -0.009, 0.],
                        [step - 0.03, 0.048, 2.63],
                        wood[(i + 1) % 7],
                    );
                }
                for d in [-1., 1.] {
                    self.block(
                        arm,
                        "Outer beam",
                        [x, -0.22, d * 1.28],
                        [len, 0.32, 0.22],
                        PLANK,
                    );
                    self.piling(arm, x + len * 0.46 * x.signum(), d * 1.27);
                    self.piling(arm, x, d * 1.27);
                }
            }
        }
        let crate_group = self.group(p, "Supply crate", [5.5, 0., -4.]);
        let box_id = self.block(
            crate_group,
            "Jump box",
            [0., 0.5, 0.],
            [1.18, 1., 1.18],
            0xb3652e,
        );
        self.solid(box_id);
        for d in [-1., 1.] {
            self.block(
                crate_group,
                "Corners",
                [0.547 * d, 0.5, 0.],
                [0.11, 1., 1.21],
                0xf0b86b,
            );
            self.block(
                crate_group,
                "Batten",
                [0., 0.5 + 0.44 * d, 0.],
                [1.23, 0.117, 1.23],
                0xf0b86b,
            );
            let cross = self.block(
                crate_group,
                "Brace",
                [0., 0.5, 0.594 * d],
                [1.18, 0.11, 0.04],
                0xffcf7e,
            );
            self.turn(cross, [0., 0., 34.]);
            let side = self.block(
                crate_group,
                "Brace",
                [0.594 * d, 0.5, 0.],
                [0.04, 0.11, 1.18],
                0xffcf7e,
            );
            self.turn(side, [34., 0., 0.]);
        }
    }

    fn beacon(&mut self) {
        let p = self.group(0, "North light", [0., 0., -11.5]);
        let rock = self.block(
            p,
            "Breakwater",
            [0., -0.62, 0.],
            [6.8, 1.24, 7.05],
            0x607281,
        );
        self.solid(rock);
        for i in 0..16 {
            let t = i as f32 * std::f32::consts::TAU / 16.;
            let x = t.cos() * 3.6;
            let z = t.sin() * 3.55;
            if z > 0. && x.abs() < 1.65 {
                continue;
            }
            self.round(
                p,
                "Granite",
                [x, -0.44, z],
                [2.55, 1.3 + (i % 4) as f32 * 0.23, 2.3],
                [0x88929a, 0x76828d, 0x5f7986][i % 3],
            );
        }
        self.block(
            p,
            "Meadow",
            [0., 0.015, -0.2],
            [6.81, 0.046, 6.55],
            0x9fbe5d,
        );
        self.block(p, "Path", [0., 0.04, 2.5], [1.52, 0.018, 1.68], 0xe8d0aa);
        let wall = self.drum(p, "Footing", [0., 0.245, 0.], 4.23, 0.49, 0x354957);
        self.solid(wall);
        self.drum(p, "Skirting", [0., 0.57, 0.], 4., 0.18, 0xb7c4c2);
        for (i, color) in [WHITE, CORAL, WHITE, CORAL, WHITE].into_iter().enumerate() {
            let tier = self.drum(
                p,
                "Masonry",
                [0., 1.35 + i as f32 * 1.4, 0.],
                3.72 - i as f32 * 0.27,
                1.402,
                color,
            );
            self.solid(tier);
        }
        self.block(p, "Door frame", [0., 1.18, 1.83], [1.08, 1.64, 0.17], NAVY);
        self.block(
            p,
            "Oak door",
            [0., 1.09, 1.93],
            [0.84, 1.36, 0.08],
            0xbe6337,
        );
        self.round(p, "Handle", [0.26, 1., 2.], [0.1; 3], GOLD);
        for i in 0..3 {
            self.block(
                p,
                "Steps",
                [0., 0.11 + i as f32 * 0.11, 2.35 - i as f32 * 0.18],
                [1.42, 0.137, 0.4],
                0xaab6b8,
            );
        }
        for (i, y) in [2.95, 4.12, 5.58, 6.92].into_iter().enumerate() {
            let r = 1.75 - 0.135 * i as f32;
            let frame = self.group(p, "Lantern window", O);
            self.turn(frame, [0., [70., 0., 70., 0.][i], 0.]);
            self.block(frame, "Frame", [0., y, r], [0.56, 0.86, 0.12], 0x4f5054);
            self.block(
                frame,
                "Glass",
                [0., y, r + 0.07],
                [0.38, 0.66, 0.04],
                0x123646,
            );
            self.block(
                frame,
                "Sill",
                [0., y - 0.46, r + 0.05],
                [0.68, 0.09, 0.22],
                CREAM,
            );
        }
        self.drum(p, "Gallery support", [0., 7.71, 0.], 3.35, 0.24, 0x435468);
        self.drum(p, "Gallery deck", [0., 7.89, 0.], 4., 0.18, NAVY);
        self.drum(p, "Lamp plinth", [0., 8.19, 0.], 2.18, 0.47, CORAL);
        self.drum(p, "Fresnel lens", [0., 9., 0.], 1.98, 1.29, 0xffca53);
        for i in 0..12 {
            let pole = self.group(p, "Gallery segment", O);
            self.turn(pole, [0., 30. * i as f32, 0.]);
            self.block(pole, "Post", [0., 8.3, 1.85], [0.07, 0.79, 0.07], NAVY);
            self.block(
                pole,
                "Handrail",
                [0., 8.66, 1.79],
                [0.99, 0.083, 0.09],
                NAVY,
            );
            if i % 2 == 0 {
                self.block(
                    pole,
                    "Mullion",
                    [0., 8.98, 0.997],
                    [0.109, 1.27, 0.12],
                    NAVY,
                );
            }
        }
        self.drum(p, "Eaves", [0., 9.66, 0.], 2.71, 0.17, NAVY);
        self.shape(
            p,
            "Lantern roof",
            "Cone",
            [0., 10.22, 0.],
            [2.78, 1.06, 2.78],
            CORAL,
        );
        self.drum(p, "Mast", [0., 11.04, 0.], 0.072, 1.45, NAVY);
        self.round(p, "Finial", [0., 10.69, 0.], [0.33; 3], GOLD);
        self.block(p, "Pennant", [0.66, 11.43, 0.], [1.34, 0.53, 0.047], CORAL);
        self.block(
            p,
            "Pennant stripe",
            [0.31, 11.43, 0.],
            [0.14, 0.55, 0.06],
            CREAM,
        );
        self.pine(p, [-2.45, 0., -0.52], 3.9);
        self.pine(p, [2.39, 0., -1.17], 3.14);
        self.pine(p, [-2.69, 0., 1.07], 2.36);
    }

    fn boat(&mut self, name: &str, x: f32, z: f32, yaw: f32, color: Paint, size: f32) {
        let p = self.group(0, name, [x, -0.65, z]);
        self.turn(p, [0., yaw, 0.]);
        self.0.get_mut(p).unwrap().scale = [size; 3];
        for (y, w, h, l, c) in [
            (0.07, 5.76, 0.44, 2.3, NAVY),
            (0.52, 6.02, 0.74, 2.56, color),
            (0.79, 6.14, 0.11, 2.62, WHITE),
            (0.91, 6.22, 0.15, 2.67, NAVY),
            (1., 5.95, 0.05, 2.53, 0xe2b27a),
        ] {
            self.shape(p, "Hull", "Cylinder", [0., y, 0.], [w, h, l], c);
        }
        self.block(p, "Deckhouse", [0.07, 1.5, 0.], [2.03, 0.99, 1.71], CREAM);
        self.block(p, "Glass", [0.08, 2.13, 0.], [1.86, 0.68, 1.56], 0x224968);
        self.block(p, "Canopy", [0.07, 2.52, 0.], [2.34, 0.18, 1.99], color);
        self.block(p, "Drip edge", [0.07, 2.39, 0.], [2.2, 0.09, 1.91], WHITE);
        for side in [-1., 1.] {
            for x in [-0.81, 0.08, 0.97] {
                self.block(
                    p,
                    "Mullion",
                    [x, 2.16, side * 0.77],
                    [0.105, 0.66, 0.1],
                    CREAM,
                );
            }
            self.block(
                p,
                "Window post",
                [0.08 + side * 0.91, 2.16, 0.],
                [0.08, 0.68, 0.085],
                CREAM,
            );
            for x in [-1.48, 0., 1.48] {
                let z = if x == 0. { 1.37 } else { 1.21 };
                let mut disc = self.drum(p, "Fender", [x, 0.66, z * side], 0.55, 0.22, NAVY);
                self.turn(disc, [90., 0., 0.]);
                disc = self.drum(p, "Hub", [x, 0.66, (z + 0.12) * side], 0.23, 0.04, 0x424656);
                self.turn(disc, [90., 0., 0.]);
            }
            for (dz, d, c) in [(0.88, 0.57, CORAL), (0.92, 0.28, WHITE)] {
                let ring = self.drum(p, "Life ring", [-0.37, 1.42, dz * side], d, 0.09, c);
                self.turn(ring, [90., 0., 0.]);
            }
        }
        self.drum(p, "Stack", [-0.45, 2.93, 0.], 0.46, 0.69, NAVY);
        self.drum(p, "Stack stripe", [-0.45, 3.05, 0.], 0.48, 0.14, CORAL);
        self.drum(p, "Mast", [0.65, 3.39, 0.], 0.067, 1.71, NAVY);
        self.block(p, "Yardarm", [0.65, 3.54, 0.], [1.41, 0.076, 0.081], CREAM);
        self.block(p, "Flag", [1.02, 3.97, 0.], [0.75, 0.39, 0.04], GOLD);
        self.round(p, "Lamp", [0.65, 4.26, 0.], [0.21; 3], CREAM);
        for (x, z) in [(-1.94, -0.29), (-1.75, 0.39)] {
            self.drum(p, "Net basket", [x, 1.24, z], 0.63, 0.47, 0xb08252);
            self.drum(p, "Rim", [x, 1.45, z], 0.67, 0.07, DARK);
        }
    }
    fn pine(&mut self, p: Id, [x, y, z]: V, h: f32) {
        self.block(
            p,
            "Trunk",
            [x, y + h * 0.19, z],
            [h * 0.1, h * 0.38, h * 0.1],
            DARK,
        );
        for (dy, w, color) in [
            (0.44, 0.57, PINE),
            (0.61, 0.47, 0x287969),
            (0.785, 0.35, 0x3e8d6c),
        ] {
            self.shape(
                p,
                "Pine",
                "Cone",
                [x, y + h * dy, z],
                [w * h, h * 0.45, w * h],
                color,
            );
        }
    }
    fn cottage(&mut self, p: Id, pos: V, yaw: f32, body: Paint, roof: Paint) {
        let house = self.group(p, "Fisherman's cottage", pos);
        self.turn(house, [0., yaw, 0.]);
        self.block(house, "Facade", [0., 1.25, 0.], [4.26, 2.5, 3.51], body);
        self.block(
            house,
            "Foundation",
            [0., 0.16, 0.],
            [4.39, 0.38, 3.59],
            0x76595a,
        );
        self.shape(
            house,
            "Gable",
            "Roof",
            [0., 3.21, 0.],
            [4.26, 1.43, 3.51],
            body,
        );
        for side in [-1., 1.] {
            let panel = self.block(
                house,
                "Roof",
                [1.17 * side, 3.17, 0.],
                [2.96, 0.21, 4.15],
                roof,
            );
            self.turn(panel, [0., 0., -34. * side]);
            let bar = self.block(
                house,
                "Bargeboard",
                [1.17 * side, 3.14, 2.06],
                [2.96, 0.16, 0.12],
                CREAM,
            );
            self.turn(bar, [0., 0., -34. * side]);
            self.block(
                house,
                "Pilaster",
                [2.065 * side, 1.38, 1.75],
                [0.13, 2.29, 0.11],
                CREAM,
            );
            self.block(
                house,
                "Window frame",
                [1.26 * side, 1.4, 1.76],
                [0.97, 1.12, 0.13],
                CREAM,
            );
            self.block(
                house,
                "Window pane",
                [1.26 * side, 1.4, 1.84],
                [0.78, 0.92, 0.04],
                NAVY,
            );
            self.block(
                house,
                "Sash",
                [1.26 * side, 1.4, 1.88],
                [0.063, 0.96, 0.041],
                CREAM,
            );
            self.block(
                house,
                "Sill",
                [1.26 * side, 0.84, 1.85],
                [1.11, 0.09, 0.26],
                CREAM,
            );
            self.block(
                house,
                "Shutter",
                [side * 2.14, 1.42, 0.],
                [0.08, 1.07, 1.47],
                CREAM,
            );
            self.block(
                house,
                "Hatch",
                [side * 2.19, 1.42, 0.],
                [0.04, 0.86, 1.22],
                NAVY,
            );
        }
        self.block(house, "Door", [0., 1.03, 1.81], [0.96, 2.07, 0.16], NAVY);
        self.block(
            house,
            "Threshold",
            [0., 0.17, 2.04],
            [1.32, 0.34, 0.68],
            0x908a81,
        );
        self.block(house, "Lintel", [0., 2.08, 1.99], [1.28, 0.14, 0.46], CREAM);
        self.block(
            house,
            "Chimney",
            [-1.07, 3.36, -0.8],
            [0.5, 1.64, 0.53],
            0x794939,
        );
        self.block(house, "Cap", [-1.07, 4.14, -0.8], [0.65, 0.19, 0.69], NAVY);
        let window = self.drum(house, "Roundel", [0., 2.84, 1.76], 0.65, 0.12, CREAM);
        self.turn(window, [90., 0., 0.]);
        let glass = self.drum(house, "Attic glass", [0., 2.84, 1.83], 0.44, 0.06, NAVY);
        self.turn(glass, [90., 0., 0.]);
    }
    fn island(&mut self, name: &str, x: f32, z: f32, yaw: f32, body: Paint, roof: Paint) {
        let p = self.group(0, name, [x, 0., z]);
        self.turn(p, [0., yaw, 0.]);
        self.shape(
            p,
            "Sea wall",
            "Cylinder",
            [0., -0.27, 0.],
            [10.44, 1.65, 8.42],
            0x5e7381,
        );
        self.shape(
            p,
            "Turf",
            "Cylinder",
            [0., 0.53, 0.],
            [10.65, 0.47, 8.57],
            0x9aba5b,
        );
        for i in 0..19 {
            let r = i as f32 * std::f32::consts::TAU / 19.;
            let n = (i * 7 % 11) as f32 * 0.101;
            self.round(
                p,
                "Foreshore",
                [(4.87 + n) * r.cos(), -0.27, (3.83 + n) * r.sin()],
                [2.6, n * 1.12 + 1.32, 2.37],
                [0x65818c, 0x839392, 0x576e7a, 0x869da1][i % 4],
            );
        }
        self.cottage(p, [0., 0.75, 0.], 0., body, roof);
        for [x, z, h] in [
            [-2.91, -1.32, 5.91],
            [-3.61, 0.19, 3.64],
            [-2.98, 1.51, 2.11],
            [3.02, -0.71, 4.65],
            [3.68, 0.42, 3.14],
            [1.92, -2.67, 6.41],
        ] {
            self.pine(p, [x, 0.66, z], h);
        }
        for n in 0..8 {
            let trim = n as f32 * 0.025;
            self.block(
                p,
                "Stairs",
                [0., 0.69 - n as f32 * 0.13, 2.57 + n as f32 * 0.4],
                [1.61 + trim, 0.27, 0.56],
                0xe5c294,
            );
        }
    }

    fn bay(&mut self) {
        let p = self.group(0, "Open water", O);
        self.shape(
            p,
            "Sound",
            "Water",
            [0., -1.65, 0.],
            [460., 2., 460.],
            0x259fb6,
        );
        for [x, z] in [
            [-11., 7.6],
            [-2.5, 10.9],
            [4.8, 0.3],
            [12.4, 5.3],
            [9.3, -8.9],
            [-5.7, -8.6],
            [-14.7, 1.9],
            [7.9, 10.04],
        ] {
            let bob = self.group(p, "Channel buoy", [x, -0.65, z]);
            self.round(bob, "Float", [0., 0.11, 0.], [0.68, 0.7, 0.68], CORAL);
            self.drum(bob, "Band", [0., 0.18, 0.], 0.69, 0.14, WHITE);
            self.drum(bob, "Lamp", [0., 0.55, 0.], 0.16, 0.23, GOLD);
        }
        let shore = self.group(0, "Sound & headlands", O);
        for i in 0..25 {
            let t = i as f32 * std::f32::consts::TAU / 25.;
            let h = 3.5 + ((i * 7) % 9) as f32;
            let r = 41. + ((i * 9) % 13) as f32;
            let x = t.cos() * r;
            let z = t.sin() * r;
            let tint = [0x77a3b2, 0x8ab7c2, 0x91bdc2, 0x688f9d][i % 4];
            self.shape(
                shore,
                "Peak",
                "Cone",
                [x, h * 0.45, z],
                [19.5, h, 18.],
                tint,
            );
            if h > 8. {
                self.shape(
                    shore,
                    "Snow field",
                    "Cone",
                    [x, h * 0.84, z],
                    [4.84, h * 0.25, 4.57],
                    0xe3f4ef,
                );
            }
            self.round(
                shore,
                "Bluff",
                [x * 0.86, -0.85, z * 0.87],
                [15.3, 5.35, 13.2],
                0x559097,
            );
        }
        for (x, z, length) in [
            (-21., -16., 15.),
            (11., -24., 17.),
            (-7., -30., 13.),
            (23., 9., 12.),
            (4., 29., 15.),
            (-23., 11., 10.),
        ] {
            self.round(
                shore,
                "Outcrop",
                [x, -0.77, z],
                [length, 3.2, 6.4],
                0x3b7274,
            );
            for i in 0..7 {
                let px = x + (i as f32 - 3.) * length * 0.104;
                let h = 2.71 + (i * 11 % 7) as f32 * 0.51;
                self.shape(
                    shore,
                    "Fir",
                    "Cone",
                    [px, h * 0.5, z + ((i * 7) % 3) as f32 * 0.61],
                    [h * 0.54, h, h * 0.54],
                    0x2a6761,
                );
            }
        }
        let sky = self.group(0, "Trade winds", O);
        for [x, y, z] in [
            [-6.9, 6.7, -6.1],
            [-4.2, 7.77, -6.4],
            [-6.9, 8.9, -9.2],
            [9.7, 5.88, -6.9],
            [10.1, 4.93, -3.4],
        ] {
            for side in [-1., 1.] {
                let wing = self.block(
                    sky,
                    "Gull",
                    [x + side * 0.24, y, z],
                    [0.57, 0.08, 0.19],
                    WHITE,
                );
                self.turn(wing, [0., 0., side * 24.]);
            }
        }
        for [x, y, z] in [
            [-22., 15., -34.],
            [12., 17., -41.],
            [32., 14.1, -15.],
            [-38., 14., -9.],
            [7., 14., 37.],
            [-26., 16., 15.],
        ] {
            for [dx, dy, r] in [[0., 0., 9.], [4., 1., 7.], [-3., 0.83, 6.], [7., -0.03, 6.]] {
                self.round(
                    sky,
                    "Cloud",
                    [x + dx, y + dy, z],
                    [r, r * 0.34, 5.2],
                    0xeaf8fb,
                );
            }
        }
    }
}

/// Build the same authored scene on every reset. Spawn and finish pads sit
/// just above the boards. The eastern crate requires a jump for its crystal.
pub fn harbor() -> Scene {
    let mut set = Set::default();
    set.markers();
    set.piers();
    set.beacon();
    set.boat("Trawler • Marigold", -6.12, 6.57, -7., CORAL, 1.);
    set.boat("Tug • Teal", 8.25, 5.78, 6., MINT, 0.89);
    set.island("West cove", -12.95, -4.6, 34., 0xf5ad44, CORAL);
    set.island("The pilot house", 11.65, -12.53, -14., CORAL, 0x214562);
    set.bay();
    set.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn harbor_round_trip_preserves_transforms_and_scene_roles() {
        let authored = harbor();
        let loaded = Scene::decode(&authored.encode()).unwrap();
        assert_eq!(authored.encode(), loaded.encode());
        assert_eq!(
            authored.world_matrices().unwrap(),
            loaded.world_matrices().unwrap()
        );
        for (kind, expected) in [("Spawn", 1), ("Goal", 1), ("Water", 1), ("Pickup", 5)] {
            assert_eq!(
                loaded.iter().filter(|(_, n)| n.kind == kind).count(),
                expected
            );
        }
    }
}
