//! Fixed-timestep character controller, lightweight box dynamics and game rules.
//! The editor owns the authored scene. Only this private play copy is changed.
use crate::terrain::{ray_hit, Surface};
use crate::{Id, Runtime, Scene, DT};
use glam::{Mat4, Vec3};
use scene_lab::Velocity;
use std::collections::HashMap;

const SPEED: f32 = 5.8;
const GRAVITY: f32 = 22.0;
const JUMP_SPEED: f32 = 8.6;
const RADIUS: f32 = 0.31;
const HEIGHT: f32 = 1.65;
const SKIN: f32 = 0.0001;

#[derive(Default, Copy, Clone)]
pub struct Input {
    /// Right, forward. The camera looks down -Z at zero yaw.
    pub movement: [f32; 2],
    pub jump: bool,
    pub yaw: f32,
}

#[derive(Clone, Copy)]
struct Bounds {
    id: Id,
    min: Vec3,
    max: Vec3,
}

#[derive(Clone, Copy)]
struct Body {
    /// Slot into Game::solids, constant for the duration of this play session.
    slot: usize,
    floor: Option<Contact>,
}

#[derive(Clone, Copy)]
struct Contact {
    slot: usize,
    top: Vec3,
    center: Vec3,
}
impl Bounds {
    // A conservative axis-aligned box around the transformed unit mesh.
    fn new(id: Id, m: Mat4) -> Self {
        let half = (m.x_axis.abs() + m.y_axis.abs() + m.z_axis.abs()).truncate() * 0.5;
        let center = m.w_axis.truncate();
        Self {
            id,
            min: center - half,
            max: center + half,
        }
    }

    fn overlaps_xz(self, p: Vec3, radius: f32) -> bool {
        p.x + radius > self.min.x
            && p.x - radius < self.max.x
            && p.z + radius > self.min.z
            && p.z - radius < self.max.z
    }
    fn center(self) -> Vec3 {
        (self.min + self.max) * 0.5
    }
    fn top(self) -> Vec3 {
        self.center().with_y(self.max.y)
    }

    /// The character blocks moving boxes. Reusing the support ID excludes
    /// that one crate from colliding with its own rider during the sweep.
    fn avatar(feet: Vec3, support: Option<Id>) -> Self {
        Self {
            id: support.unwrap_or(0),
            min: feet - Vec3::new(RADIUS, 0., RADIUS),
            max: feet + Vec3::new(RADIUS, HEIGHT, RADIUS),
        }
    }

    fn overlaps_axes(self, other: Self, skip: usize) -> bool {
        (0..3).all(|i| {
            i == skip || (self.max[i] > other.min[i] + SKIN && self.min[i] < other.max[i] - SKIN)
        })
    }

    /// Advance by at most delta along one axis. Testing the swept interval
    /// prevents a fast body skipping a thin wall or falling through a floor.
    fn sweep(&mut self, solids: &[Bounds], axis: usize, delta: f32) -> Option<usize> {
        if delta == 0. {
            return None;
        }
        let sign = delta.signum();
        let mut distance = delta.abs();
        let mut hit = None;
        for (i, &b) in solids.iter().enumerate() {
            if self.id == b.id || !self.overlaps_axes(b, axis) {
                continue;
            }
            let gap = if sign > 0. {
                b.min[axis] - self.max[axis]
            } else {
                self.min[axis] - b.max[axis]
            };
            // Vertical resolution also removes shallow overlaps at placement.
            let placed = axis == 1 && sign < 0. && self.center().y >= b.max.y - SKIN;
            if gap <= distance && (gap >= -SKIN || placed) {
                distance = gap;
                hit = Some(i);
            }
        }
        self.min[axis] += sign * distance;
        self.max[axis] += sign * distance;
        hit
    }

    fn touches(self, p: Vec3) -> bool {
        self.overlaps_xz(p, RADIUS - SKIN)
            && p.y + HEIGHT > self.min.y + SKIN
            && p.y < self.max.y - SKIN
    }

    fn camera_hit(self, eye: Vec3, dir: Vec3, limit: f32) -> Option<f32> {
        let mut near = 0.0_f32;
        let mut far = limit;
        for i in 0..3 {
            let lo = self.min[i] - 0.12 - eye[i];
            let hi = self.max[i] + 0.12 - eye[i];
            if dir[i].abs() < 1e-7 {
                if lo > 0.0 || hi < 0.0 {
                    return None;
                }
                continue;
            }
            let a = lo / dir[i];
            let b = hi / dir[i];
            near = near.max(a.min(b));
            far = far.min(a.max(b));
            if far < near {
                return None;
            }
        }
        Some(near)
    }
}

#[derive(Clone)]
pub struct Game {
    pub scene: Scene,
    pub player: Vec3,
    pub yaw: f32,
    pub collected: usize,
    pub total: usize,
    pub won: bool,
    pub message: String,
    pub target: Option<Vec3>,
    pub sound: bool,

    runtime: Runtime,
    scripted: bool,
    solids: Vec<Bounds>,
    water: Vec<Bounds>,
    surfaces: Vec<Surface>,
    solid_index: HashMap<Id, usize>,
    water_index: HashMap<Id, usize>,
    bodies: Vec<Body>,
    pickups: Vec<Id>,
    goals: Vec<Id>,
    spawn: Vec3,
    velocity: Vec3,
    support: Option<Id>,
    jump_grace: u8,
    jump_buffer: u8,
    last_jump: bool,
    notice: u16,
}

impl Game {
    pub fn new(scene: &Scene) -> Self {
        Self::create(scene, false)
    }

    /// Custom scripts own the objectives, score, messages and win conditions.
    pub fn player_overlaps(&self, id: Id) -> bool {
        let Some(m) = self.world(id) else {
            return false;
        };
        let bounds = Bounds::new(id, m);
        let p = self.player;
        bounds.overlaps_xz(p, RADIUS + 0.002)
            && p.y <= bounds.max.y + 0.002
            && p.y + HEIGHT >= bounds.min.y - 0.002
    }
    // Rebuild indices only on structural changes. Preserve the running controller and HUD.
    pub fn replace_runtime_scene(&mut self, scene: Scene) -> Result<(), String> {
        scene.validate()?;
        let next = Self::new_scripted(&scene);
        self.scene = next.scene;
        self.runtime = next.runtime;
        self.solids = next.solids;
        self.water = next.water;
        self.surfaces = next.surfaces;
        self.bodies = next.bodies;
        self.solid_index = next.solid_index;
        self.water_index = next.water_index;
        if self
            .support
            .is_some_and(|id| !self.solid_index.contains_key(&id))
        {
            self.support = None;
        }
        Ok(())
    }
    pub fn new_scripted(scene: &Scene) -> Self {
        Self::create(scene, true)
    }

    fn create(scene: &Scene, scripted: bool) -> Self {
        let mut runtime = scene.bake().expect("play mode requires a validated scene");
        let mut spawn = None;
        let mut yaw = 0.0;
        let mut solids = Vec::new();
        let mut water = Vec::new();
        let mut surfaces = Vec::new();
        let mut pickups = Vec::new();
        let mut goals = Vec::new();
        let mut bodies = Vec::new();
        for (id, m) in runtime.matrices() {
            let node = scene.get(id).unwrap();
            match node.kind.as_str() {
                "Spawn" if spawn.is_none() => {
                    spawn = Some(m.w_axis.truncate());
                    yaw = node.rotation[1].to_radians();
                }
                "Spawn" | "Group" | "PointLight" => {}
                "Water" => water.push(Bounds::new(id, m)),
                "Terrain" => {
                    if let Some(mesh) = node.mesh.as_ref().filter(|_| node.solid) {
                        surfaces.push(Surface {
                            id,
                            model: m,
                            mesh: mesh.clone(),
                        });
                    }
                }
                "Pickup" | "Goal" if scripted => {}
                "Pickup" => pickups.push(id),
                "Goal" => goals.push(id),
                "RigidBody" => {
                    bodies.push(Body {
                        slot: solids.len(),
                        floor: None,
                    });
                    solids.push(Bounds::new(id, m));
                }
                _ if node.solid => solids.push(Bounds::new(id, m)),
                _ => {}
            }
        }

        for b in &bodies {
            // The solver advances these bodies itself. Avoid integrating twice.
            runtime.detach::<Velocity>(solids[b.slot].id);
        }
        let solid_index = solids.iter().enumerate().map(|(i, b)| (b.id, i)).collect();
        let water_index = water.iter().enumerate().map(|(i, b)| (b.id, i)).collect();
        let mut spawn = spawn.unwrap_or_else(|| {
            let mut p = Vec3::ZERO;
            for b in &solids {
                if b.overlaps_xz(p, RADIUS) {
                    p.y = p.y.max(b.max.y);
                }
            }
            p
        });
        for surface in &surfaces {
            if let Some(y) = surface.height(spawn) {
                spawn.y = spawn.y.max(y);
            }
        }
        let mut game = Self {
            scene: scene.clone(),
            player: spawn,
            yaw,
            total: pickups.len(),
            collected: 0,
            won: false,
            message: String::new(),
            target: None,
            sound: true,
            runtime,
            scripted,
            bodies,
            solid_index,
            water_index,
            solids,
            water,
            surfaces,
            pickups,
            goals,
            spawn,
            velocity: Vec3::ZERO,
            support: None,
            jump_grace: 0,
            jump_buffer: 0,
            last_jump: false,
            notice: 0,
        };
        if !scripted {
            game.update_target();
        }
        game
    }

    pub fn matrices(&self) -> impl Iterator<Item = (Id, Mat4)> + '_ {
        self.runtime.matrices()
    }

    pub fn world(&self, id: Id) -> Option<Mat4> {
        self.runtime.world(id)
    }

    pub fn teleport(&mut self, position: Vec3) {
        if !position.is_finite() {
            return;
        }
        self.player = position;
        self.velocity = Vec3::ZERO;
        self.support = None;
        self.jump_grace = 0;
        self.jump_buffer = 0;
    }

    pub fn play_sound(&self, name: &str) {
        if self.sound {
            match name {
                "jump" => play(Cue::Jump),
                "pickup" => play(Cue::Pickup),
                "fall" => play(Cue::Fall),
                "win" => play(Cue::Win),
                _ => {}
            }
        }
    }

    /// Commit a batch of script-authored local transforms without rebaking
    /// geometry, the entire scene hierarchy or unrelated component tables.
    pub fn script_sync(&mut self, changed: &[Id]) -> Result<(), String> {
        if changed.is_empty() {
            return Ok(());
        }
        // Reject malformed local edits before queuing any of them in the runtime.
        for &id in changed {
            let n = self.scene.get(id)?;
            if !Vec3::from(n.velocity).is_finite()
                || n.scale.contains(&0.)
                || !n.local_matrix().is_finite()
            {
                return Err(format!("Invalid velocity or transform on {}", n.name));
            }
        }
        for &id in changed {
            let n = self.scene.get(id)?;
            self.runtime.set_local_matrix(id, n.local_matrix())?;
            let current = self.runtime.component::<Velocity>(id).map(|v| v.0);
            if n.kind == "RigidBody" || n.velocity == [0.; 3] {
                if current.is_none() {
                    continue;
                }
                self.runtime.detach::<Velocity>(id);
            } else if current != Some(n.velocity) {
                self.runtime.attach(id, Velocity(n.velocity))?;
            }
        }
        self.runtime.sync();
        if self.runtime.changed_matrices().any(|(_, m)| !m.is_finite()) {
            return Err("Transform overflow during script update".into());
        }
        self.sync_colliders();
        Ok(())
    }

    #[cfg(test)]
    pub fn sync_node(&mut self, id: Id) -> Result<(), String> {
        self.script_sync(&[id])
    }

    pub fn grounded(&self) -> bool {
        self.support.is_some()
    }

    pub fn camera_distance(&self, from: Vec3, toward: Vec3) -> f32 {
        let ray = toward - from;
        let mut length = ray.length();
        let direction = ray.normalize_or_zero();
        for b in &self.solids {
            if let Some(hit) = b.camera_hit(from, direction, length) {
                length = (hit - 0.05).max(0.0);
            }
        }
        for s in &self.surfaces {
            if let Some(t) = ray_hit(&s.mesh, s.model, from, direction) {
                length = length.min((t - 0.13).max(0.));
            }
        }
        length
    }

    fn feedback(&mut self, cue: Cue, text: &str) {
        self.message.clear();
        self.message.push_str(text);
        self.notice = 88;
        if self.sound {
            play(cue);
        }
    }

    fn update_target(&mut self) {
        let targets = if self.pickups.is_empty() {
            &self.goals
        } else {
            &self.pickups
        };
        self.target = targets
            .iter()
            .filter_map(|&id| self.runtime.world(id))
            .map(|m| m.w_axis.truncate())
            .min_by(|a, b| {
                a.distance_squared(self.player)
                    .total_cmp(&b.distance_squared(self.player))
            });
        if self.notice == 0 {
            let hint = if !self.pickups.is_empty() {
                "Collect the gold crystals"
            } else if !self.goals.is_empty() {
                "Reach the goal"
            } else {
                "Explore the scene"
            };
            if self.message != hint {
                self.message.clear();
                self.message.push_str(hint);
            }
        }
    }

    fn step_scene(&mut self) {
        self.runtime.tick();
        for (id, _) in self.runtime.query::<Velocity>() {
            if let (Ok(node), Some(position)) = (self.scene.get_mut(id), self.runtime.local(id)) {
                node.position = position;
            }
        }
        self.sync_colliders();
        if !self.bodies.is_empty() {
            self.step_boxes();
        }
    }

    fn sync_colliders(&mut self) {
        for (id, m) in self.runtime.changed_matrices() {
            if let Some(&i) = self.solid_index.get(&id) {
                let next = Bounds::new(id, m);
                if Some(id) == self.support {
                    self.player += next.top() - self.solids[i].top();
                }
                self.solids[i] = next;
            } else if let Some(&i) = self.water_index.get(&id) {
                self.water[i] = Bounds::new(id, m);
            } else if let Some(s) = self.surfaces.iter_mut().find(|s| s.id == id) {
                if self.support == Some(id) {
                    let carried = (m * s.model.inverse()).transform_point3(self.player);
                    if carried.is_finite() {
                        self.player = carried;
                    }
                }
                s.model = m;
            }
        }
    }

    /// Linear box dynamics in world space. There is no spin, bounce or
    /// general impulse solver. Lower boxes settle first to support stacks.
    fn step_boxes(&mut self) {
        // A temporary collider keeps the player out of the authored scene.
        let avatar = self.solids.len();
        self.solids.push(Bounds::avatar(self.player, self.support));
        let solids = &self.solids;
        self.bodies.sort_unstable_by(|a, b| {
            solids[a.slot]
                .min
                .y
                .total_cmp(&solids[b.slot].min.y)
                .then_with(|| a.slot.cmp(&b.slot))
        });
        for body in &mut self.bodies {
            let slot = body.slot;
            let start = self.solids[slot];
            let id = start.id;
            let Ok(node) = self.scene.get_mut(id) else {
                continue;
            };
            let mut vel = Vec3::from(node.velocity);
            let mut carry = Vec3::ZERO;
            if let Some(contact) = body.floor {
                let support = self.solids[contact.slot];
                // A shared parent or a script may have moved the body since
                // the last collision pass. Don't apply that translation twice.
                if start.center().abs_diff_eq(contact.center, SKIN) {
                    carry = support.top() - contact.top;
                }
                if vel == Vec3::ZERO
                    && carry == Vec3::ZERO
                    && (start.min.y - support.max.y).abs() < SKIN
                    && start.overlaps_axes(support, 1)
                {
                    body.floor = Some(Contact {
                        slot: contact.slot,
                        top: support.top(),
                        center: start.center(),
                    });
                    continue;
                }
            }
            let mut next = start;
            // Translate the contact plane first. The stack is sorted bottom
            // first, so a crate above us still has its previous height here.
            // Sweeping *into* that crate would block a lift under the stack.
            next.min.y += carry.y;
            next.max.y += carry.y;
            carry.y = 0.;
            vel.y = (vel.y - GRAVITY * DT).max(-55.);
            for axis in [0, 2, 1] {
                let delta = vel[axis] * DT + carry[axis];
                let hit = next.sweep(&self.solids, axis, delta);
                if hit.is_some() {
                    vel[axis] = 0.;
                }
                if axis == 1 {
                    body.floor = if delta <= 0. {
                        // Don't anchor to the player. A body on the player's
                        // head can fall once the player walks away.
                        hit.filter(|&i| i != avatar).map(|i| Contact {
                            slot: i,
                            top: self.solids[i].top(),
                            center: next.center(),
                        })
                    } else {
                        None
                    };
                }
            }
            let mut on_ground = body.floor.is_some();
            if vel.y <= 0. {
                for s in &self.surfaces {
                    if let Some(y) = s.height(next.center()) {
                        if y >= next.min.y && y <= start.min.y + 0.25 {
                            let lift = y - next.min.y;
                            next.min.y = y;
                            next.max.y += lift;
                            vel.y = 0.;
                            body.floor = None;
                            on_ground = true;
                        }
                    }
                }
            }
            if on_ground {
                let drift = vel.with_y(0.);
                vel -= drift.clamp_length_max(10. * DT);
                if vel.length_squared() < 1e-7 {
                    vel = Vec3::ZERO;
                }
            }
            node.velocity = vel.to_array();
            let delta = next.center() - start.center();
            if delta == Vec3::ZERO {
                continue;
            }
            let parent = self.runtime.world(node.parent).unwrap_or(Mat4::IDENTITY);
            let local = Vec3::from(node.position) + parent.inverse().transform_vector3(delta);
            if self.runtime.set_position(id, local.to_array()).is_err() {
                continue;
            }
            node.position = local.to_array();
            // Following boxes must see this position immediately. Other render
            // transforms and child colliders are refreshed together afterwards.
            if self.support == Some(id) {
                self.player += delta;
                self.solids[avatar] = Bounds::avatar(self.player, self.support);
            }
            self.solids[slot] = next;
        }
        self.solids.pop();
        self.runtime.sync();
        self.sync_colliders();
    }

    fn move_player(&mut self, input: Input) {
        self.yaw = input.yaw;
        let (s, c) = self.yaw.sin_cos();
        let [side, forward] = input.movement;
        let dir =
            Vec3::new(side * c + forward * s, 0., side * s - forward * c).clamp_length_max(1.0);
        let horizontal = Vec3::new(self.velocity.x, 0., self.velocity.z);
        let acceleration = if self.grounded() { 52.0 } else { 31.0 };
        self.velocity += (dir * SPEED - horizontal).clamp_length_max(acceleration * DT);

        // Allow a jump just before touching down or just after leaving an edge.
        if input.jump && !self.last_jump {
            self.jump_buffer = 8;
        }
        self.last_jump = input.jump;
        if self.grounded() {
            self.jump_grace = 6;
        }
        if self.jump_buffer > 0 && self.jump_grace > 0 {
            self.jump_buffer = 0;
            self.jump_grace = 0;
            self.velocity.y = JUMP_SPEED;
            if self.sound {
                play(Cue::Jump);
            }
        }
        self.jump_buffer = self.jump_buffer.saturating_sub(1);
        self.jump_grace = self.jump_grace.saturating_sub(1);
        self.velocity.y = (self.velocity.y - GRAVITY * DT).max(-26.0);

        // Resolve lateral axes independently to slide along crates and walls.
        for axis in [0, 2] {
            let delta = self.velocity[axis] * DT;
            if delta == 0.0 {
                continue;
            }
            let old = self.player[axis];
            self.player[axis] += delta;
            for b in &self.solids {
                if !b.touches(self.player) {
                    continue;
                }
                let edge = if delta > 0.0 {
                    b.min[axis] - RADIUS
                } else {
                    b.max[axis] + RADIUS
                };
                if (edge - old) * delta >= -SKIN {
                    if !self.bodies.is_empty() {
                        if let Ok(node) = self.scene.get_mut(b.id) {
                            if node.kind == "RigidBody" {
                                node.velocity[axis] = delta.signum() * 2.35;
                            }
                        }
                    }
                    self.player[axis] = edge;
                    self.velocity[axis] = 0.;
                }
            }
        }

        let y0 = self.player.y;
        self.player.y += self.velocity.y * DT;
        let previous = self.support;
        self.support = None;
        for b in &self.solids {
            if !b.overlaps_xz(self.player, RADIUS - SKIN) {
                continue;
            }
            if y0 >= b.max.y - SKIN && self.player.y <= b.max.y {
                self.player.y = b.max.y;
                self.velocity.y = 0.;
                self.support = Some(b.id);
            } else if y0 + HEIGHT <= b.min.y + SKIN && self.player.y + HEIGHT >= b.min.y {
                self.player.y = b.min.y - HEIGHT;
                self.velocity.y = 0.;
            }
        }
        // Keep feet on the exact triangle when walking downhill. Do not snap
        // on the upward part of a jump, or when stepping off a real ledge.
        if self.velocity.y <= 0. {
            for s in &self.surfaces {
                let Some(y) = s.height(self.player) else {
                    continue;
                };
                let snap = if previous == Some(s.id) && self.support.is_none() {
                    0.18
                } else {
                    SKIN
                };
                if self.player.y <= y + snap && y <= y0 + 0.28 {
                    self.player.y = y;
                    self.velocity.y = 0.;
                    self.support = Some(s.id);
                }
            }
        }
    }

    pub fn tick(&mut self, input: Input) {
        if self.won {
            return;
        }
        self.notice = self.notice.saturating_sub(1);
        self.step_scene();
        self.move_player(input);
        let fell = self.player.y < self.spawn.y - 15.0
            || self
                .water
                .iter()
                .any(|b| self.player.y <= b.max.y && b.overlaps_xz(self.player, 0.0));
        if fell {
            self.teleport(self.spawn);
            if self.scripted {
                self.play_sound("fall");
            } else {
                self.feedback(Cue::Fall, "Back at spawn");
                self.update_target();
            }
            return;
        }
        if self.scripted {
            return;
        }
        for i in (0..self.pickups.len()).rev() {
            let id = self.pickups[i];
            let Some(world) = self.runtime.world(id) else {
                continue;
            };
            let offset = world.w_axis.truncate() - self.player;
            if offset.x * offset.x + offset.z * offset.z <= 0.92 * 0.92
                && (-0.45..=HEIGHT).contains(&offset.y)
            {
                // Preserve stable IDs and any attached children in the play copy.
                self.scene.get_mut(id).unwrap().kind = "Group".into();
                self.pickups.swap_remove(i);
                self.collected += 1;
                self.feedback(
                    Cue::Pickup,
                    if self.pickups.is_empty() {
                        "All collected! Reach the goal"
                    } else {
                        "Crystal collected"
                    },
                );
            }
        }

        let at_goal = self.goals.iter().any(|&id| {
            self.runtime.world(id).is_some_and(|m| {
                let d = m.w_axis.truncate() - self.player;
                d.y.abs() <= 1.5 && d.x * d.x + d.z * d.z <= 1.15 * 1.15
            })
        });
        if self.pickups.is_empty() && (at_goal || (self.goals.is_empty() && self.total > 0)) {
            self.won = true;
            self.target = None;
            self.feedback(Cue::Win, "Mission complete!");
        } else {
            self.update_target();
        }
    }
}

#[derive(Clone, Copy)]
enum Cue {
    Jump,
    Pickup,
    Fall,
    Win,
}

#[cfg(any(windows, test))]
fn sound_bank() -> &'static [Vec<u16>; 4] {
    use std::sync::OnceLock;
    // PCM wave buffers are cached for the lifetime of the process. Notes have a
    // short attack and exponential decay so switching cues does not sustain a tone.
    fn wave(notes: &[f32], ms: u32) -> Vec<u16> {
        const RATE: u32 = 22050;
        let frames = RATE * ms / 1000;
        let data_bytes = frames * notes.len() as u32 * 2;
        let mut result = Vec::with_capacity(22 + data_bytes as usize / 2);
        let header = [
            u32::from_le_bytes(*b"RIFF"),
            36 + data_bytes,
            u32::from_le_bytes(*b"WAVE"),
            u32::from_le_bytes(*b"fmt "),
            16,
            0x00010001,
            RATE,
            RATE * 2,
            0x00100002,
            u32::from_le_bytes(*b"data"),
            data_bytes,
        ];
        for field in header {
            result.extend([field as u16, (field >> 16) as u16]);
        }
        for &hz in notes {
            for frame in 0..frames {
                let t = frame as f32 / RATE as f32;
                let envelope = (t * 250.).min(1.) * (-5. * frame as f32 / frames as f32).exp();
                let phase = std::f32::consts::TAU * hz * t;
                let sample = (phase.sin() + 0.17 * (2. * phase).sin()) * envelope * 6600.;
                result.push(sample as i16 as u16);
            }
        }
        result
    }
    static SOUNDS: OnceLock<[Vec<u16>; 4]> = OnceLock::new();
    SOUNDS.get_or_init(|| {
        [
            wave(&[330., 440.], 50),
            wave(&[659.25, 987.77], 105),
            wave(&[293.66, 220., 146.83], 80),
            wave(&[523.25, 659.25, 783.99, 1046.50], 150),
        ]
    })
}

#[cfg(any(not(windows), test))]
fn play(_: Cue) {}

#[cfg(all(windows, not(test)))]
fn play(cue: Cue) {
    #[link(name = "winmm")]
    extern "system" {
        fn PlaySoundW(sound: *const u16, module: *mut std::ffi::c_void, flags: u32) -> i32;
    }
    let sounds = sound_bank();
    // SAFETY: SND_MEMORY | SND_ASYNC | SND_NODEFAULT. All bytes remain valid
    // during and after asynchronous playback. The null module is required here.
    unsafe {
        PlaySoundW(sounds[cue as usize].as_ptr(), std::ptr::null_mut(), 0x0007);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_cues_contain_valid_non_silent_pcm() {
        for samples in sound_bank() {
            let field =
                |n: usize| u32::from(samples[n * 2]) | (u32::from(samples[n * 2 + 1]) << 16);
            assert_eq!(field(0).to_le_bytes(), *b"RIFF");
            assert_eq!(field(1) + 8, samples.len() as u32 * 2);
            assert_eq!(field(2).to_le_bytes(), *b"WAVE");
            assert_eq!(field(5), 0x00010001);
            assert_eq!(field(6), 22050);
            assert_eq!(field(8), 0x00100002);
            assert_eq!(field(9).to_le_bytes(), *b"data");
            assert_eq!(field(10) + 44, samples.len() as u32 * 2);
            assert!(samples[22..].iter().any(|n| *n != 0));
        }
    }
    fn floor() -> Scene {
        let mut scene = Scene::default();
        let id = scene.insert(0, "Deck").unwrap();
        let node = scene.get_mut(id).unwrap();
        node.scale = [20., 0.5, 20.];
        node.position = [0., -0.25, 0.];
        node.solid = true;
        scene
    }

    fn add_box(s: &mut Scene, parent: Id, xyz: [f32; 3]) -> Id {
        let id = s.insert(parent, "Box").unwrap();
        let node = s.get_mut(id).unwrap();
        node.kind = "RigidBody".into();
        node.position = xyz;
        id
    }

    fn center(g: &Game, id: Id) -> Vec3 {
        g.world(id).unwrap().w_axis.truncate()
    }
    fn settle(g: &mut Game, steps: usize) {
        for _ in 0..steps {
            g.tick(Input::default())
        }
    }

    #[test]
    fn scripted_mode_does_not_overwrite_objectives() {
        let mut s = floor();
        for kind in ["Pickup", "Goal"] {
            let id = s.insert(0, kind).unwrap();
            s.get_mut(id).unwrap().kind = kind.into();
        }
        let mut g = Game::new_scripted(&s);
        g.message = "Custom objective".into();
        g.target = Some(Vec3::X);
        g.total = 10;
        g.collected = 2;
        settle(&mut g, 4);
        g.teleport(Vec3::Y * -20.);
        g.tick(Input::default());
        assert!(!g.won);
        assert_eq!((g.collected, g.total), (2, 10));
        assert_eq!(g.target, Some(Vec3::X));
        assert_eq!(g.message, "Custom objective");
        assert_eq!(g.scene.get(2).unwrap().kind, "Pickup");
        assert_eq!(g.player, Vec3::ZERO);
    }

    #[test]
    fn script_edits_change_velocity_and_carry_platform_riders() {
        let mut s = floor();
        let group = s.insert(0, "Rail").unwrap();
        s.get_mut(group).unwrap().kind = "Group".into();
        s.reparent(1, group).unwrap();
        let mut g = Game::new_scripted(&s);
        settle(&mut g, 2);
        g.scene.get_mut(group).unwrap().position = [2., 1., 0.];
        g.scene.get_mut(group).unwrap().velocity = [0., 0., -2.];
        g.script_sync(&[group, group]).unwrap();
        assert_eq!(g.player, Vec3::new(2., 1., 0.));
        settle(&mut g, 60);
        assert!(g.player.distance(Vec3::new(2., 1., -2.)) < 0.001);
        g.scene.get_mut(group).unwrap().velocity = [0.; 3];
        g.sync_node(group).unwrap();
        let settled = g.player;
        g.script_sync(&[]).unwrap();
        settle(&mut g, 30);
        assert_eq!(g.player, settled);
        assert_eq!(s.get(group).unwrap().position, [0.; 3]);
        assert!(g.sync_node(999).is_err());
        g.scene.get_mut(group).unwrap().scale = [1., 0., 1.];
        assert!(g.sync_node(group).is_err());
    }

    #[test]
    fn rigid_stack_sleeps_and_wakes_when_support_shrinks() {
        let mut s = floor();
        let top = add_box(&mut s, 0, [2., 6., 0.]);
        let bottom = add_box(&mut s, 0, [2., 2., 0.]);
        let mut g = Game::new(&s);
        settle(&mut g, 240);
        assert!((center(&g, bottom).y - 0.5).abs() < SKIN);
        assert!((center(&g, top).y - 1.5).abs() < SKIN);
        assert_eq!(g.scene.get(top).unwrap().velocity, [0.; 3]);
        g.scene.get_mut(bottom).unwrap().velocity = [5., 0., 0.];
        g.sync_node(bottom).unwrap();
        settle(&mut g, 15);
        assert!(center(&g, bottom).x > 2.5);
        assert!((center(&g, bottom).x - center(&g, top).x).abs() < SKIN);
        g.scene.get_mut(1).unwrap().scale[0] = 1.;
        g.sync_node(1).unwrap();
        settle(&mut g, 60);
        assert!(center(&g, top).y < 0.);
        assert_eq!(s.get(bottom).unwrap().position, [2., 2., 0.]);
    }

    #[test]
    fn lifting_platform_carries_boxes_without_jitter_or_double_motion() {
        let mut s = floor();
        let a = add_box(&mut s, 0, [2., 0.5, 0.]);
        let b = add_box(&mut s, 0, [2., 1.5, 0.]);
        let group = s.insert(0, "Group").unwrap();
        s.get_mut(group).unwrap().kind = "Group".into();
        s.reparent(1, group).unwrap();
        let child = add_box(&mut s, group, [-2., 0.5, 0.]);
        let mut g = Game::new(&s);
        settle(&mut g, 3);
        g.scene.get_mut(group).unwrap().velocity = [1., 2., 0.];
        g.sync_node(group).unwrap();
        for i in 1..=60 {
            settle(&mut g, 1);
            let offset = Vec3::new(1., 2., 0.) * (i as f32 * DT);
            for id in [a, b, child] {
                let expected = offset + Vec3::from(s.get(id).unwrap().position);
                assert!(
                    center(&g, id).distance(expected) < 0.001,
                    "tick {i} body {id} should be {expected}, got {}",
                    center(&g, id)
                );
            }
        }
    }

    #[test]
    fn rotated_scaled_parent_does_not_change_gravity_or_integrate_twice() {
        let mut s = floor();
        let group = s.insert(0, "Parent").unwrap();
        let n = s.get_mut(group).unwrap();
        n.kind = "Group".into();
        n.scale = [1., 2., 0.5];
        n.rotation = [0., 0., 90.];
        let body = add_box(&mut s, group, [4., 1., 0.]);
        s.get_mut(body).unwrap().velocity = [1., 0., 0.];
        let mut g = Game::new(&s);
        let start = center(&g, body);
        settle(&mut g, 1);
        let first = center(&g, body);
        assert!((first.x - start.x - DT).abs() < SKIN);
        assert!((first.y - start.y + GRAVITY * DT * DT).abs() < SKIN);
        settle(&mut g, 90);
        assert!((center(&g, body).y - 0.5).abs() < SKIN);
    }

    #[test]
    fn fast_box_cannot_tunnel_through_thin_wall() {
        let mut s = floor();
        let wall = s.insert(0, "Wall").unwrap();
        let n = s.get_mut(wall).unwrap();
        n.position = [5., 1., 0.];
        n.scale = [0.02, 2., 2.];
        n.solid = true;
        let body = add_box(&mut s, 0, [2., 0.5, 0.]);
        s.get_mut(body).unwrap().velocity = [600., 0., 0.];
        let mut g = Game::new(&s);
        settle(&mut g, 2);
        assert!((center(&g, body).x - 4.49).abs() < SKIN);
        assert_eq!(g.scene.get(body).unwrap().velocity, [0.; 3]);
    }

    #[test]
    fn fast_and_falling_boxes_do_not_cross_player() {
        let mut s = floor();
        let spawn = s.insert(0, "Start").unwrap();
        s.get_mut(spawn).unwrap().kind = "Spawn".into();
        let falling = add_box(&mut s, 0, [0., 4., 0.]);
        let incoming = add_box(&mut s, 0, [-3., 0.5, 0.]);
        s.get_mut(incoming).unwrap().velocity = [600., 0., 0.];
        let mut g = Game::new(&s);
        settle(&mut g, 90);
        assert!((center(&g, incoming).x + 0.5 + RADIUS).abs() < SKIN);
        assert!((center(&g, falling).y - 0.5 - HEIGHT).abs() < SKIN);
        assert_eq!(g.solids.len(), 3);
        // Clear the adjacent box from the landing area before stepping away.
        g.scene.get_mut(incoming).unwrap().position[0] = -3.;
        g.sync_node(incoming).unwrap();
        for _ in 0..60 {
            g.tick(Input {
                movement: [0., 1.],
                ..Input::default()
            });
        }
        assert!((center(&g, falling).y - 0.5).abs() < SKIN);
    }

    #[test]
    fn player_pushes_a_crate_and_can_jump_onto_it() {
        let mut s = floor();
        let body = add_box(&mut s, 0, [0., 0.5, -2.]);
        let mut g = Game::new(&s);
        for _ in 0..35 {
            g.tick(Input {
                movement: [0., 1.],
                ..Input::default()
            });
        }
        assert!(center(&g, body).z < -2.3);
        assert!(g.player.z - center(&g, body).z >= 0.5 + RADIUS - SKIN);
        settle(&mut g, 30);
        g.tick(Input {
            jump: true,
            ..Input::default()
        });
        for _ in 0..20 {
            g.tick(Input {
                movement: [0., 1.],
                ..Input::default()
            });
        }
        settle(&mut g, 50);
        assert_eq!(g.support, Some(body));
        assert!((g.player.y - 1.).abs() < SKIN);
    }

    #[test]
    fn inputs_follow_camera_and_hold_does_not_auto_jump() {
        let mut g = Game::new(&floor());
        for _ in 0..10 {
            g.tick(Input::default());
        }
        assert!(g.grounded());
        let mut apex = 0.0_f32;
        for _ in 0..60 {
            g.tick(Input {
                movement: [0., 1.],
                jump: true,
                yaw: std::f32::consts::FRAC_PI_2,
            });
            apex = apex.max(g.player.y);
        }
        assert!((1.5..1.7).contains(&apex));
        assert!(g.player.x > 4.9 && g.player.z.abs() < 0.001);
        assert!(g.grounded());
    }

    #[test]
    fn solid_blocks_avatar_and_camera() {
        let mut s = floor();
        let id = s.insert(0, "Wall").unwrap();
        let n = s.get_mut(id).unwrap();
        n.position = [0., 2., -3.];
        n.scale = [6., 4., 0.5];
        n.solid = true;
        let mut g = Game::new(&s);
        let dist = g.camera_distance(Vec3::Y, Vec3::new(0., 1., -5.));
        assert!(dist > 2.3 && dist < 2.75);
        for _ in 0..90 {
            g.tick(Input {
                movement: [0., 1.],
                ..Input::default()
            });
        }
        assert!((g.player.z + 2.75 - RADIUS).abs() < 0.001);
    }

    #[test]
    fn platform_motion_is_inherited_without_editing_source() {
        let mut s = floor();
        s.get_mut(1).unwrap().velocity = [1., 0., 0.];
        let mut g = Game::new(&s);
        for _ in 0..61 {
            g.tick(Input::default());
        }
        assert!((g.player.x - 1.).abs() < 0.001);
        assert_eq!(s.get(1).unwrap().position[0], 0.);
        assert!(g.scene.get(1).unwrap().position[0] > 1.);
        assert!(g.matrices().next().unwrap().1.w_axis.x > 1.);
    }

    #[test]
    fn pickups_persist_across_falls_and_reset_on_restart() {
        let mut s = floor();
        for (name, x) in [("Pickup", 0.), ("Goal", 2.)] {
            let id = s.insert(0, name).unwrap();
            let n = s.get_mut(id).unwrap();
            n.kind = name.to_string();
            n.position = [x, 0.5, 0.];
        }
        let mut g = Game::new(&s);
        g.tick(Input::default());
        assert_eq!(g.collected, 1);
        assert!(!g.won);
        g.player = Vec3::new(15., -16., 0.);
        g.tick(Input::default());
        assert_eq!(g.player, Vec3::ZERO);
        assert_eq!(g.collected, 1);
        for _ in 0..25 {
            g.tick(Input {
                movement: [1., 0.],
                ..Input::default()
            });
        }
        assert!(g.won);
        assert_eq!(Game::new(&s).collected, 0);
        assert_eq!(s.get(2).unwrap().kind, "Pickup");
    }

    #[test]
    fn harbor_mission_can_be_won_using_only_player_inputs() {
        let mut g = Game::new(&crate::world::harbor());
        assert_eq!(g.total, 5);
        let start = g.player;
        // Walk off the side and wait for the water trigger.
        for _ in 0..60 {
            g.tick(Input {
                movement: [1., 0.],
                ..Input::default()
            });
            if g.message == "Back at spawn" {
                break;
            }
        }
        assert!(g.player.distance(start) < 0.01);
        // The right-hand crystal on the second pier requires jumping.
        let waypoints = [
            (0., 2.5),
            (-6., 2.5),
            (5.5, 2.5),
            (0., 2.5),
            (0., -4.),
            (-5.5, -4.),
            (5.5, -4.),
            (0., -4.),
            (0., -7.),
        ];
        for (x, z) in waypoints {
            let toward_crate = (x, z) == (5.5, -4.);
            for _ in 0..180 {
                let dx = x - g.player.x;
                let dz = z - g.player.z;
                let distance = f32::hypot(dx, dz);
                if distance < 0.14 || g.won {
                    break;
                }
                let jump = toward_crate && g.player.x > 3.15 && g.player.x < 3.6;
                g.tick(Input {
                    movement: [dx * 2.0, -dz * 2.0],
                    jump,
                    yaw: 0.,
                });
            }
            assert!(
                g.won || f32::hypot(x - g.player.x, z - g.player.z) < 0.14,
                "missed ({x},{z}) from {:?}",
                g.player
            );
        }
        assert!(g.won);
        assert_eq!(g.collected, 5);
    }
}
