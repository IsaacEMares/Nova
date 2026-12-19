#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
pub use scene_lab::{Id, Node, Runtime, Scene, DT};
mod game;
mod mesh;
mod renderer;
mod world;

use eframe::egui::{self, *};
use glam::{Mat4, Vec3};
use renderer::Renderer;
use std::path::PathBuf;

fn snapshot(ctx: &Context, path: &PathBuf, frame: u32) {
    if frame == 6 {
        ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
    }
    if frame > 100 {
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }
    let img = ctx.input(|i| {
        i.events.iter().find_map(|e| match e {
            Event::Screenshot { image, .. } => Some(image.clone()),
            _ => None,
        })
    });
    if let Some(img) = img {
        let mut enc = png::Encoder::new(
            std::fs::File::create(path).unwrap(),
            img.width() as u32,
            img.height() as u32,
        );
        enc.set_color(png::ColorType::Rgba);
        let mut w = enc.write_header().unwrap();
        let bytes = img
            .pixels
            .iter()
            .flat_map(|p| p.to_array())
            .collect::<Vec<_>>();
        w.write_image_data(&bytes).unwrap();
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }
    ctx.request_repaint();
}
mod assets;
mod behavior;
mod bindings;
mod camera;
mod code;
mod debug;
mod effects;
mod frame_stats;
mod lighting;
mod placement;
mod prefab;
mod project;
mod script;
mod templates;
mod terrain;
mod workspace;
use workspace::{Tab, Workspace};
mod import;
mod package;
mod panels;
mod viewport;
use camera::Camera;
use game::Game;
use panels::{accent, theme};
use std::{collections::HashSet, time::Instant};
const MINT: Color32 = Color32::from_rgb(96, 225, 192);
const GOLD: Color32 = Color32::from_rgb(255, 203, 80);
const MUTED: Color32 = Color32::from_rgb(158, 173, 195);
const CORAL: Color32 = Color32::from_rgb(255, 138, 131);
const BAR: Color32 = Color32::from_rgb(19, 23, 30);
const PANEL: Color32 = Color32::from_rgb(31, 36, 46);
const BLOCK: Color32 = Color32::from_rgb(48, 56, 70);
const LINE: Color32 = Color32::from_rgb(53, 63, 78);

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let capture = args
        .windows(2)
        .find(|a| a[0] == "--snapshot")
        .map(|a| PathBuf::from(&a[1]));
    let log = std::env::current_exe().unwrap().with_extension("log");
    let path = log.clone();
    std::panic::set_hook(Box::new(move |err| {
        let _ = std::fs::write(&path, err.to_string());
    }));
    let embedded = match package::embedded_game() {
        Ok(e) => e,
        Err(e) => {
            let _ = std::fs::write(log, e);
            return;
        }
    };
    let player = embedded.is_some();
    let sample = args.iter().any(|s| s == "--relay");
    let lab = args.iter().any(|s| s == "--physics");
    let (name, scene, source, scripted) = embedded.unwrap_or_else(|| {
        if args.iter().any(|a| a == "--ridge") {
            (
                "Windmill Ridge".to_owned(),
                terrain::sample(),
                String::new(),
                false,
            )
        } else if sample || lab {
            (
                if lab { "Physics lab" } else { "Sky Relay" }.to_owned(),
                templates::relay(lab),
                script::STARTER.to_string(),
                true,
            )
        } else {
            (
                "Beacon Harbor".to_owned(),
                world::harbor(),
                script::HARBOR.to_string(),
                false,
            )
        }
    });
    if !player && args.contains(&"--export-demo".to_string()) {
        if let Err(e) = package::export_game(&name, &scene, &source, scripted) {
            let _ = std::fs::write(log, e);
        }
        return;
    }
    let preview = player || args.contains(&"--play".to_string());
    let mut pixels = vec![0u8; 64 * 64 * 4];
    for y in 0..64_i32 {
        for x in 0..64_i32 {
            let index = ((y * 64 + x) * 4) as usize;
            let mut color = [19, 23, 30, 255];
            for (cy, c) in [
                (46, [34, 118, 131, 255]),
                (33, [53, 176, 165, 255]),
                (20, [96, 225, 192, 255]),
            ] {
                let d = (x - 32).abs() + 2 * (y - cy).abs();
                if d <= 25 {
                    color = c
                } else if d < 31 {
                    color = [19, 23, 30, 255]
                }
            }
            pixels[index..index + 4].copy_from_slice(&color);
        }
    }
    let opts = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        viewport: ViewportBuilder::default()
            .with_icon(IconData {
                rgba: pixels,
                width: 64,
                height: 64,
            })
            .with_inner_size([1360., 820.])
            .with_min_inner_size([920., 540.]),
        ..Default::default()
    };
    let title = if player {
        name.clone()
    } else {
        "Nova   /   3D Studio".into()
    };
    if let Err(e) = eframe::run_native(
        &title,
        opts,
        Box::new(move |cc| {
            theme(&cc.egui_ctx);
            let mut a = App::new(
                Renderer::new(cc.wgpu_render_state.as_ref().unwrap()),
                scene,
                name,
                player,
                capture,
            );
            a.ws.source = source;
            a.ws.scripted = scripted;
            a.stats = args.iter().any(|s| s == "--stats");
            if args.iter().any(|s| s == "--code") {
                a.ws.tab = Tab::Code;
            }
            if args.iter().any(|s| s == "--assets") {
                a.ws.tab = Tab::Assets;
            }
            if args.iter().any(|s| s == "--projects") {
                a.dialog = Dialog::Open;
            }
            if args.iter().any(|s| s == "--dusk") {
                a.set_dusk();
            }
            let breakpoint = args
                .windows(2)
                .find(|a| a[0] == "--debug-line")
                .and_then(|a| a[1].parse::<usize>().ok());
            if let Some(line) = breakpoint.filter(|_| !player && a.ws.scripted) {
                if line > 0 {
                    a.ws.breakpoints.insert(line);
                }
                a.ws.tab = Tab::Code;
                a.start_play(true);
            } else if preview {
                a.play();
            }
            Ok(Box::new(a))
        }),
    ) {
        let _ = std::fs::write(log, e.to_string());
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Dialog {
    None,
    Save,
    Export,
    Open,
    Help,
    Demo,
    New,
    Sample,
    Ridge,
    Generate,
    Prefab,
    Physics,
    Reload,
    NewProject,
    History,
    Keys,
    Close,
}
struct App {
    ws: Workspace,
    program: Option<script::Script>,
    renderer: Renderer,
    scene: Scene,
    rt: Runtime,
    game: Option<Game>,
    batch: mesh::Batch,
    cam: Camera,
    playcam: Camera,
    player: bool,
    selected: Id,
    open: HashSet<Id>,
    search: String,
    scroll_to: bool,
    name: String,
    filename: String,
    dirty: bool,
    dialog: Dialog,
    prev_dialog: Dialog,
    status: String,
    error: String,
    undo: Vec<(Scene, Id, behavior::Removed)>,
    redo: Vec<(Scene, Id, behavior::Removed)>,
    recorded: bool,
    held: bool,
    allow_close: bool,
    counter: u32,
    capture: Option<PathBuf>,
    clock: Instant,
    prev: Instant,
    elapsed: f32,
    frames: frame_stats::FrameHistory,
    stats: bool,
    tick_ms: f32,
    axis: Option<(usize, Vec2)>,
    phase: f32,
    heading: f32,
    sound: bool,
    paused: bool,
    playtime: f32,
    queued_jump: bool,
}
fn blank() -> Scene {
    let mut s = Scene::default();
    for (kind, name, y, size, color) in [
        ("Cube", "Ground", -0.25, [20., 0.5, 20.], [0.37, 0.63, 0.52]),
        (
            "Spawn",
            "Player start",
            0.02,
            [1.4, 0.04, 1.4],
            [0.3, 0.9, 0.8],
        ),
    ] {
        let id = s.insert(0, name).unwrap();
        let n = s.get_mut(id).unwrap();
        n.position[1] = y;
        n.scale = size;
        n.kind = kind.into();
        n.color = color;
        n.solid = kind == "Cube";
    }
    s
}
impl App {
    fn new(
        renderer: Renderer,
        scene: Scene,
        name: String,
        player: bool,
        capture: Option<PathBuf>,
    ) -> Self {
        let rt = scene.bake().unwrap();
        let selected = scene
            .iter()
            .find(|(_, n)| n.name == "Crystal 3")
            .map(|(id, _)| id)
            .unwrap_or(1);
        Self {
            ws: Workspace::default(),
            program: None,
            renderer,
            scene,
            rt,
            game: None,
            batch: Default::default(),
            cam: Camera::default(),
            playcam: Camera::default(),
            player,
            selected,
            open: HashSet::from([1]),
            search: String::new(),
            scroll_to: false,
            filename: name.clone(),
            name,
            dirty: false,
            dialog: Dialog::None,
            prev_dialog: Dialog::None,
            status: "Ready".into(),
            error: String::new(),
            undo: vec![],
            redo: vec![],
            recorded: false,
            held: false,
            allow_close: false,
            counter: 0,
            capture,
            clock: Instant::now(),
            prev: Instant::now(),
            elapsed: 0.,
            frames: Default::default(),
            stats: false,
            tick_ms: 0.,
            axis: None,
            phase: 0.,
            heading: 0.,
            sound: true,
            paused: false,
            playtime: 0.,
            queued_jump: false,
        }
    }
    fn play(&mut self) {
        self.start_play(self.ws.debugger.is_some());
    }
    fn start_play(&mut self, debugging: bool) {
        self.ws.debugger = None;
        if let Err(e) = self.scene.validate() {
            self.status = e;
            return;
        }
        self.ws.problem.clear();
        self.frames.reset();
        self.program = None;
        self.ws.live = false;
        self.ws.pending.clear();
        let mut g = if self.ws.scripted {
            Game::new_scripted(&self.scene)
        } else {
            Game::new(&self.scene)
        };
        g.sound = self.sound;
        let initial = (g.player, g.yaw);
        if debugging && self.ws.scripted && !self.player {
            match debug::Session::start(self.ws.source.clone(), &mut g, self.ws.breakpoints.clone())
            {
                Ok(d) => self.ws.debugger = Some(d),
                Err(e) => {
                    self.script_error(e);
                    return;
                }
            }
        } else if self.ws.scripted {
            match script::Script::new(&self.ws.source, &mut g) {
                Ok(s) => self.program = Some(s),
                Err(e) => {
                    self.script_error(e);
                    return;
                }
            }
        }
        let (player, yaw) = if self.debug_paused() {
            initial
        } else {
            (g.player, g.yaw)
        };
        self.playcam = Camera {
            pivot: player + Vec3::Y,
            yaw,
            dist: 6.2,
            pitch: 0.37,
        };
        self.heading = yaw;
        self.game = Some(g);
        self.elapsed = 0.;
        self.paused = false;
        self.playtime = 0.;
        self.queued_jump = false;
    }
    fn stop(&mut self, ctx: &Context) {
        self.ws.debugger = None;
        self.frames.reset();
        if self.player {
            ctx.send_viewport_cmd(ViewportCommand::Close)
        } else {
            self.game = None;
            self.program = None;
            self.ws.live = false;
            self.status = "Returned to edit mode".into();
        }
    }
    fn record(&mut self) {
        if self.recorded {
            return;
        }
        if self.undo.len() >= 48 {
            self.undo.remove(0);
        }
        self.undo.push((
            self.scene.clone(),
            self.selected,
            behavior::Removed::default(),
        ));
        self.redo.clear();
        self.dirty = true;
        self.recorded = true;
    }
    fn rebake(&mut self) {
        match self.scene.bake() {
            Ok(rt) => {
                self.rt = rt;
            }
            Err(e) => self.status = e,
        }
    }
    fn undo(&mut self, redo: bool) {
        let (src, dst) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if let Some((scene, id, restore)) = src.pop() {
            let (code, removed) =
                behavior::transition(&self.ws.source, &self.scene, &scene, &restore);
            self.ws.set_code(code);
            dst.push((
                std::mem::replace(&mut self.scene, scene),
                self.selected,
                removed,
            ));
            self.select(id);
            self.dirty = true;
            self.rebake();
            self.status = if redo { "Redone" } else { "Undone" }.into();
        }
    }
    fn select(&mut self, id: Id) {
        self.selected = id;
        self.scroll_to = true;
        self.search.clear();
        let mut i = id;
        while let Ok(n) = self.scene.get(i) {
            self.open.insert(n.parent);
            i = n.parent;
        }
    }
    fn drop_glb(&mut self, path: &std::path::Path, site: placement::Site) -> Result<(), String> {
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("glb"))
        {
            return Err("Drop a binary glTF (.glb) model".into());
        }
        let metadata = path.metadata().map_err(|e| e.to_string())?;
        if !metadata.is_file() || metadata.len() > 32 * 1024 * 1024 {
            return Err("Use a GLB file up to 32 MiB".into());
        }
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        let mut next = self.scene.clone();
        let id = import::append(
            &mut next,
            &bytes,
            path.file_stem().and_then(|n| n.to_str()).unwrap_or("Model"),
        )?;
        self.insert_at(next, id, site, true)?;
        self.open.insert(id);
        Ok(())
    }
    fn focus(&mut self) {
        if let Some(m) = self.rt.world(self.selected) {
            self.cam.pivot = m.w_axis.truncate();
            let extent = m
                .x_axis
                .length()
                .max(m.y_axis.length())
                .max(m.z_axis.length());
            self.cam.dist = if self.scene.get(self.selected).unwrap().kind == "Group" {
                11.
            } else {
                (extent * 3.2).clamp(2.8, 110.)
            };
        }
    }
    fn add(&mut self, k: &str, site: placement::Site) {
        let mut draft = self.scene.clone();
        match draft.insert(0, k) {
            Ok(id) => {
                let n = draft.get_mut(id).unwrap();
                n.kind = k.into();

                n.solid = matches!(
                    k,
                    "RigidBody" | "Cube" | "Cylinder" | "Sphere" | "Roof" | "Cone"
                );
                match k {
                    "Fire" | "Fountain" | "Sparkles" | "Bobbing" | "Spinner" => {
                        n.color = match k {
                            "Fire" => [1., 0.28, 0.04],
                            "Fountain" => [0.16, 0.66, 1.],
                            _ => [1., 0.7, 0.18],
                        }
                    }
                    "RigidBody" => {
                        n.color = [1., 0.47, 0.23];
                    }
                    "Spawn" | "Goal" => {
                        n.scale = [1.6, 0.04, 1.6];

                        n.color = [0.12, 0.88, 0.7]
                    }
                    "Pickup" => n.color = [1., 0.73, 0.06],
                    "Water" => {
                        n.scale = [50., 0.4, 50.];
                        n.color = [0.1, 0.63, 0.78]
                    }
                    "PointLight" => n.color = [1., 0.72, 0.32],
                    _ => {}
                }
                if let Err(e) = self.insert_at(draft, id, site, false) {
                    self.status = e;
                }
            }
            Err(e) => self.status = e,
        }
    }
    fn duplicate(&mut self) {
        if self.selected == 0 {
            return;
        }
        let mut next = self.scene.clone();
        let result = next
            .duplicate_with_ids(self.selected)
            .and_then(|(id, map)| {
                let extra = behavior::remap(&self.ws.source, &map);
                let code = behavior::merge(&self.ws.source, &extra)?;
                next.get_mut(id)?.position[0] += 1.2;
                next.validate()?;
                Ok((id, code))
            });
        match result {
            Ok((id, code)) => {
                self.record();
                self.scene = next;
                self.ws.set_code(code);
                self.select(id);
                self.rebake();
                self.status = "Duplicate created".into();
            }
            Err(e) => self.status = e,
        }
    }
    fn delete(&mut self) {
        if self.selected == 0 {
            return;
        }
        let mut next = self.scene.clone();
        if let Ok(k) = next.remove_subtree(self.selected) {
            let (code, removed) = behavior::transition(
                &self.ws.source,
                &self.scene,
                &next,
                &behavior::Removed::default(),
            );
            self.record();
            if let Some(entry) = self.undo.last_mut() {
                entry.2 = removed;
            }
            self.ws.set_code(code);
            self.scene = next;
            self.selected = 0;
            self.rebake();
            self.status = format!("Removed {k} nodes  ·  Ctrl+Z to undo");
        }
    }
    fn replace(&mut self, s: Scene, name: String) {
        self.scene = s;
        self.rebake();
        self.name = name;
        self.open.clear();
        self.open.insert(1);
        self.cam = Camera::default();
        self.selected = self.scene.iter().next().map(|(id, _)| id).unwrap_or(0);
        self.undo.clear();
        self.redo.clear();
        self.search.clear();
        self.dirty = false;
        self.dialog = Dialog::None;
        self.status = "Scene loaded".into();
    }
}
