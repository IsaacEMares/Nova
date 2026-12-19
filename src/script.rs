//! Per-play Rhai VM. All edits affect the current play copy only.
use crate::{
    game::{Game, Input},
    Id, Scene, DT,
};
use glam::Vec3;
use rhai::{CallFnOptions, Dynamic, Engine, EvalAltResult, Scope, AST};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
};

pub const STARTER: &str = r#"// Power the cube, then reach the finish pad.
let powered = false;

fn on_start() {
    message("Find the spinning cube");
    target("Cube");
    counter(0, 1);
}

fn update() {
    rotate("Cube", 0, 80 * dt(), 0);
    if !powered {
        if near("Cube", 2.6) {
            message("Press E to power the cube");
            if pressed("e") {
                powered = true;
                color("Cube", 0.2, 1.0, 0.6);
                color("Finish", 0.2, 1.0, 0.6);
                target("Finish");
                sound("pickup");
                add_score(100);
                counter(1, 1);
                message("Step on the green pad");
            }
        } else {
            message("Find the spinning cube");
        }
    } else if near("Finish", 1.15) {
        win("Power restored!");
    }
}
"#;

pub const HARBOR: &str = r#"// Collect the crystals in order. C toggles the beacon.
let route = ["Crystal 1", "Crystal 2", "Crystal 3",
             "Crystal 4", "Crystal 5", "Beacon pad"];
let index = 0;
let blue = false;

fn on_start() {
    counter(0, 5);
    target(route[index]);
    message("Follow marker 1   /   C for color");
}

fn update() {
    if pressed("c") {
        blue = !blue;
        if blue {
            color("Fresnel lens", 0.1, 0.9, 1.0);
        } else {
            color("Fresnel lens", 1.0, 0.8, 0.2);
        }
    }
    let marker = route[index];
    if near(marker, 1.2) {
        if index == 5 {
            win("Beacon online!");
        } else {
            position(marker, 0, -20, 0);
            sound("pickup");
            index += 1;
            add_score(10);
            counter(index, 5);
            target(route[index]);
            if index == 5 {
                message("Reach the lighthouse");
            } else {
                message("Follow marker " + (index + 1));
            }
        }
    }
}
"#;

pub const HELP: &str = r#"Rhai · scene script
Globals run once, then on_start() runs once. update() runs 60 times per simulated second. Both functions are optional. Globals persist until restart.

Node names are case sensitive. Duplicate names use the lowest ID. Transform edits use local coordinates and angles in degrees. The player position is at the feet. near() tests against the player's vertical span.

exists("Cube")
x(name)   y(name)   z(name)
world_x(name)   world_y(name)   world_z(name)
position(name, x, y, z)
translate(name, dx, dy, dz)
rotation(name, x, y, z)
rotate(name, dx, dy, dz)
scale(name, x, y, z)
velocity(name, x, y, z)
color(name, red, green, blue)   // 0 to 1
distance(name)   near(name, radius)
touching(nameA, nameB)   // world bounds

dt()   time()   grounded()
key("e")   pressed("e")
player_x()   player_y()   player_z()
teleport(x, y, z)

message("Text")   win("Text")
counter(current, total)
score()   add_score(amount)   set_score(value)
target(name)   clear_target()
sound("jump")   // pickup, win, fall

Object blocks start with // @node ID. Each has private globals and its own on_start and update. Use "@self" for its object. Contact uses the player and object bounds.
fn on_enter() {}
fn on_exit() {}
fn on_interact() {}   // E during contact
create_object("Cube", "Box", 0, 2, 0)
destroy("Box")   // includes children
Use let to store state. Use // for comments. Infinite loops, large values and overly complex scripts trigger errors. Changes made during play reset when you stop."#;

type Failure = Box<EvalAltResult>;
type Out<T> = Result<T, Failure>;

/// Move the game into the host during callbacks. Native functions can access
/// the live simulation without raw pointers or a fresh scene clone per tick.
struct Host {
    game: Game,
    names: HashMap<String, Id>,
    changed: HashSet<Id>,
    target: Option<Id>,
    held: HashSet<String>,
    previous: HashSet<String>,
    score: i64,
    ticks: u64,
    sound_played: bool,
    owner: Id,
    edits: u8,
}

impl Host {
    fn new(game: &Game) -> Self {
        let mut names = HashMap::new();
        for (id, n) in game.scene.iter() {
            names.entry(n.name.clone()).or_insert(id);
        }
        Self {
            game: Game::new_scripted(&Scene::default()),
            names,
            changed: HashSet::new(),
            target: None,
            held: HashSet::new(),
            previous: HashSet::new(),
            score: 0,
            ticks: 0,
            sound_played: false,
            owner: 0,
            edits: 0,
        }
    }
    fn id(&self, name: &str) -> Out<Id> {
        if name == "@self" && self.owner != 0 {
            return Ok(self.owner);
        }
        self.names
            .get(name)
            .copied()
            .ok_or_else(|| format!("Unknown scene node '{name}'").into())
    }
    fn structural(&mut self, scene: Scene) -> Out<()> {
        if self.edits >= 8 {
            return Err("Limit of eight structural edits per tick".into());
        }
        self.game.replace_runtime_scene(scene)?;
        self.edits += 1;
        self.changed.clear();
        self.names.clear();
        for (id, node) in self.game.scene.iter() {
            self.names.entry(node.name.clone()).or_insert(id);
        }
        Ok(())
    }
    fn sync(&mut self) -> Out<()> {
        if self.changed.is_empty() {
            return Ok(());
        }
        let changed = self.changed.drain().collect::<Vec<_>>();
        self.game.script_sync(&changed)?;
        Ok(())
    }
    fn center(&mut self, id: Id) -> Out<Vec3> {
        self.sync()?;
        self.game
            .world(id)
            .map(|m| m.w_axis.truncate())
            .ok_or_else(|| "Missing world transform".into())
    }
    fn bounds(&mut self, name: &str) -> Out<(Vec3, Vec3)> {
        let id = self.id(name)?;
        self.sync()?;
        let m = self.game.world(id).ok_or("Missing world transform")?;
        let half = (m.x_axis.abs() + m.y_axis.abs() + m.z_axis.abs()).truncate() * 0.5;
        Ok((m.w_axis.truncate(), half))
    }
    fn edit(&mut self, name: &str, op: &str, v: Vec3) -> Out<()> {
        let id = self.id(name)?;
        let n = self.game.scene.get_mut(id)?;
        match op {
            "position" => n.position = v.into(),
            "translate" => n.position = (Vec3::from(n.position) + v).into(),
            "rotation" => n.rotation = v.into(),
            "rotate" => {
                n.rotation = (Vec3::from(n.rotation) + v)
                    .rem_euclid(Vec3::splat(360.))
                    .into()
            }
            "scale" => {
                if v.abs().min_element() < 0.0001 {
                    return Err("Scale must be nonzero".into());
                }
                n.scale = v.into();
            }
            "velocity" => n.velocity = v.into(),
            "color" => {
                if v.min_element() < 0. || v.max_element() > 1. {
                    return Err("Color channels must lie in 0..1".into());
                }
                n.color = v.into();
                return Ok(());
            }
            _ => return Err("Unknown transform operation".into()),
        }
        self.changed.insert(id);
        Ok(())
    }
}

fn number(n: Dynamic) -> Out<f32> {
    let x = if let Ok(v) = n.as_int() {
        v as f32
    } else {
        n.as_float().map_err(|_| "Expected a number")? as f32
    };
    if !x.is_finite() || x.abs() > 1_000_000. {
        return Err("Expected a finite number within +/-1,000,000".into());
    }
    Ok(x)
}

fn engine() -> Engine {
    let mut e = Engine::new();
    e.set_max_operations(20_000)
        .set_max_call_levels(16)
        .set_max_expr_depths(48, 24)
        .set_max_variables(128)
        .set_max_functions(64)
        .set_max_string_size(4096)
        .set_max_array_size(256)
        .set_max_map_size(128)
        .disable_symbol("eval")
        .disable_symbol("sleep")
        .on_print(|_| {})
        .on_debug(|_, _, _| {});
    // Rhai's standard sleep functions block the UI thread even with no_time.
    // Override both signatures for calls made via a dynamic function pointer.
    e.register_fn("sleep", |_: i64| -> Out<()> {
        Err("Use time() to schedule actions across ticks".into())
    });
    e.register_fn("sleep", |_: f64| -> Out<()> {
        Err("Use time() to schedule actions across ticks".into())
    });
    e
}

fn diagnostic(offset: usize, position: rhai::Position, err: impl std::fmt::Display) -> String {
    match position.line() {
        Some(line) if offset != 0 => format!("Document line {}  /  {err}", offset + line),
        _ => err.to_string(),
    }
}
fn parse(e: &Engine, src: &str, offset: usize) -> Result<AST, String> {
    if src.len() > 256 * 1024 {
        return Err("Maximum script size is 256 KiB".into());
    }
    let ast = e
        .compile(src)
        .map_err(|err| diagnostic(offset, err.position(), err))?;
    for f in ast.iter_functions() {
        if matches!(
            f.name,
            "update" | "on_start" | "on_enter" | "on_exit" | "on_interact"
        ) && !f.params.is_empty()
        {
            return Err(format!(
                "Define fn {}() with no arguments. Use dt() for seconds per tick.",
                f.name
            ));
        }
    }
    Ok(ast)
}
/// Run the same startup and first idle step for the editor and exported games.
/// Game::new_scripted requires a valid scene. The authored scene stays untouched.
pub fn check(source: &str, scene: &Scene) -> Result<(), String> {
    scene.validate()?;
    preflight(source, Game::new_scripted(scene))
}

fn preflight(source: &str, mut trial: Game) -> Result<(), String> {
    trial.sound = false;
    trial.won = false;
    let mut program = Script::new(source, &mut trial)?;
    let input = Input::default();
    trial.tick(input);
    program.tick(&mut trial, input)
}

/// The trial must never advance the actual clock, physics, or script globals.
/// Start a fresh VM on a copy of the paused game only after the trial passes.
pub fn reload(source: &str, paused: &Game) -> Result<(Game, Script), String> {
    preflight(source, paused.clone())?;
    let mut next = paused.clone();
    next.won = false;
    next.sound = false;
    let program = Script::new(source, &mut next)?;
    next.sound = paused.sound;
    Ok((next, program))
}

fn bind(e: &mut Engine, host: &Arc<Mutex<Host>>) {
    macro_rules! bind {
        ($name:expr, |$h:ident $(,$a:ident:$ty:ty)*| -> $ret:ty $block:block) => {{
            let shared=Arc::clone(host);
            e.register_fn($name,move |$($a:$ty),*|->Out<$ret>{
                let $h=&mut *shared.lock().map_err(|_|"VM host unavailable")?;
                $block
            });
        }}
    }
    for op in [
        "position",
        "translate",
        "rotation",
        "rotate",
        "velocity",
        "scale",
        "color",
    ] {
        bind!(op, |h,
                   name: &str,
                   x: Dynamic,
                   y: Dynamic,
                   z: Dynamic|
         -> () {
            h.edit(name, op, Vec3::new(number(x)?, number(y)?, number(z)?))
        });
    }
    for (i, axis) in ["x", "y", "z"].into_iter().enumerate() {
        bind!(axis, |h, name: &str| -> f64 {
            Ok(h.game.scene.get(h.id(name)?)?.position[i] as f64)
        });
        bind!(format!("world_{axis}"), |h, name: &str| -> f64 {
            Ok(h.center(h.id(name)?)?[i] as f64)
        });
        bind!(format!("player_{axis}"), |h| -> f64 {
            Ok(h.game.player[i] as f64)
        });
    }
    e.register_fn("dt", || DT as f64);
    bind!("time", |h| -> f64 { Ok(h.ticks as f64 / 60.0) });
    bind!("grounded", |h| -> bool { Ok(h.game.grounded()) });
    bind!("create_object", |h,
                            kind: &str,
                            name: &str,
                            x: Dynamic,
                            y: Dynamic,
                            z: Dynamic|
     -> () {
        if !matches!(
            kind,
            "Cube"
                | "Sphere"
                | "Cylinder"
                | "RigidBody"
                | "PointLight"
                | "Group"
                | "Fire"
                | "Sparkles"
                | "Fountain"
        ) {
            return Err("Unsupported spawn type".into());
        }
        if name == "@self"
            || h.names.contains_key(name)
            || name.len() > 80
            || name.trim().is_empty()
        {
            return Err("Choose a unique object name up to 80 bytes".into());
        }
        if h.game.scene.len() >= 250000 || h.edits >= 8 {
            return Err("Spawn limit reached".into());
        }
        let p = [number(x)?, number(y)?, number(z)?];
        let mut scene = h.game.scene.clone();
        let id = scene.insert(0, name)?;
        let n = scene.get_mut(id)?;
        n.position = p;
        n.kind = kind.into();
        n.solid = matches!(kind, "Cube" | "Sphere" | "Cylinder" | "RigidBody");
        h.structural(scene)
    });
    bind!("destroy", |h, name: &str| -> () {
        let id = h.id(name)?;
        let mut scene = h.game.scene.clone();
        scene.remove_subtree(id)?;
        h.structural(scene)
    });
    bind!("exists", |h, name: &str| -> bool {
        Ok(h.id(name).is_ok_and(|id| h.game.scene.get(id).is_ok()))
    });
    bind!("distance", |h, name: &str| -> f64 {
        Ok(h.center(h.id(name)?)?.distance(h.game.player) as f64)
    });
    bind!("near", |h, name: &str, r: Dynamic| -> bool {
        let d = h.center(h.id(name)?)? - h.game.player;
        Ok((d - Vec3::Y * d.y.clamp(0., 1.65)).length() <= number(r)?)
    });
    bind!("touching", |h, first: &str, second: &str| -> bool {
        let (a, asize) = h.bounds(first)?;
        let (b, bsize) = h.bounds(second)?;
        Ok((a - b)
            .abs()
            .cmple(asize + bsize + Vec3::splat(0.0001))
            .all())
    });
    bind!("teleport", |h, x: Dynamic, y: Dynamic, z: Dynamic| -> () {
        h.game
            .teleport(Vec3::new(number(x)?, number(y)?, number(z)?));
        Ok(())
    });
    bind!("key", |h, k: &str| -> bool {
        Ok(h.held.contains(&k.to_ascii_lowercase()))
    });
    bind!("pressed", |h, k: &str| -> bool {
        let key = k.to_ascii_lowercase();
        Ok(h.held.contains(&key) && !h.previous.contains(&key))
    });
    bind!("score", |h| -> i64 { Ok(h.score) });
    bind!("set_score", |h, value: i64| -> () {
        h.score = value;
        Ok(())
    });
    bind!("add_score", |h, value: i64| -> () {
        h.score = h.score.saturating_add(value);
        Ok(())
    });
    bind!("target", |h, name: &str| -> () {
        h.target = Some(h.id(name)?);
        Ok(())
    });
    bind!("clear_target", |h| -> () {
        h.target = None;
        Ok(())
    });
    bind!("counter", |h, num: i64, total: i64| -> () {
        if num < 0 || total < 0 || num > total || total > 999999 {
            return Err("Use 0 <= count <= total <= 999999".into());
        }
        h.game.collected = num as usize;
        h.game.total = total as usize;
        Ok(())
    });
    bind!("sound", |h, cue: &str| -> () {
        if !matches!(cue, "pickup" | "win" | "jump" | "fall") {
            return Err("Expected jump, win, fall or pickup".into());
        }
        if !h.sound_played {
            h.game.play_sound(cue);
            h.sound_played = true;
        }
        Ok(())
    });
    bind!("message", |h, msg: &str| -> () {
        h.game.message = msg.chars().take(90).collect();
        Ok(())
    });
    bind!("win", |h, msg: &str| -> () {
        if !h.game.won {
            h.game.play_sound("win")
        }
        h.game.message = msg.chars().take(90).collect();
        h.game.won = true;
        h.target = None;
        Ok(())
    });
}

struct Unit {
    offset: usize,
    owner: Id,
    inside: bool,
    enter: bool,
    exit: bool,
    interact: bool,
    ast: AST,
    scope: Scope<'static>,
    start: bool,
    update: bool,
}
pub struct Script {
    hook: Option<crate::debug::Hook>,
    engine: Engine,
    units: Vec<Unit>,
    host: Arc<Mutex<Host>>,
    keys: Vec<String>,
    pub score: i64,
}

impl Script {
    pub fn new(source: &str, game: &mut Game) -> Result<Self, String> {
        Self::with_hook(source, game, None)
    }
    pub fn with_hook(
        source: &str,
        game: &mut Game,
        hook: Option<crate::debug::Hook>,
    ) -> Result<Self, String> {
        let mut engine = engine();
        let host = Arc::new(Mutex::new(Host::new(game)));
        bind(&mut engine, &host);
        if let Some(h) = &hook {
            h.install(&mut engine);
        }
        if source.len() > 256 * 1024 {
            return Err("Maximum script size is 256 KiB".into());
        }
        let mut units = Vec::new();
        let mut owner = 0;
        let mut code = String::new();
        let mut seen = HashSet::new();
        let mut offset = 0;
        for (i, line) in source
            .lines()
            .chain(std::iter::once("// @node 0"))
            .enumerate()
        {
            if let Some(id) = line.trim().strip_prefix("// @node ") {
                if !seen.insert(owner) {
                    return Err(format!("Duplicate script for node #{owner}"));
                }
                if units.len() >= 65 {
                    return Err("Limit of 64 object scripts".into());
                }
                let ast =
                    parse(&engine, &code, offset).map_err(|e| format!("Script #{owner}  {e}"))?;
                let has = |name: &str| ast.iter_functions().any(|f| f.name == name);
                if owner == 0 && (has("on_enter") || has("on_exit") || has("on_interact")) {
                    return Err(
                        "Attach contact callbacks to an object using Attach selected".into(),
                    );
                }
                units.push(Unit {
                    offset,
                    owner,
                    inside: false,
                    enter: has("on_enter"),
                    exit: has("on_exit"),
                    interact: has("on_interact"),
                    start: has("on_start"),
                    update: has("update"),
                    ast,
                    scope: Scope::new(),
                });
                owner = id
                    .trim()
                    .parse()
                    .map_err(|_| "Invalid node script header")?;
                if owner != 0 && game.scene.get(owner).is_err() {
                    return Err(format!(
                        "Node #{owner} missing. Remove its // @node block or undo deletion."
                    ));
                }
                code.clear();
                offset = i + 1;
            } else {
                code.push_str(line);
                code.push('\n');
            }
        }
        let mut script = Self {
            hook,
            engine,
            units,
            host,
            keys: vec![],
            score: 0,
        };
        script.run(game, None)?;
        Ok(script)
    }
    pub fn set_keys(&mut self, keys: &[String]) {
        keys.clone_into(&mut self.keys);
    }
    pub fn tick(&mut self, game: &mut Game, input: Input) -> Result<(), String> {
        if !game.won {
            self.run(game, Some(input))?;
        }
        Ok(())
    }
    pub fn inspect(&self) -> Vec<String> {
        let mut rows = Vec::new();
        for u in &self.units {
            for (key, _, value) in u.scope.iter_raw() {
                let text = if value.is_array() || value.is_map() {
                    value.type_name().to_owned()
                } else {
                    value.to_string().chars().take(100).collect()
                };
                rows.push(format!("#{}    {} = {}", u.owner, key, text));
                if rows.len() >= 100 {
                    return rows;
                }
            }
        }
        rows
    }
    fn dispatch(&mut self, startup: bool) -> Out<()> {
        for unit in &mut self.units {
            let owner = unit.owner;
            if let Some(h) = &self.hook {
                h.unit(owner, unit.offset);
            }
            let (inside, pressed) = {
                let mut h = self.host.lock().unwrap();
                h.owner = owner;
                if owner != 0 && h.game.scene.get(owner).is_err() {
                    continue;
                }
                if !startup && (unit.enter || unit.exit || unit.interact) {
                    h.sync()?;
                    (
                        h.game.player_overlaps(owner),
                        h.held.contains("e") && !h.previous.contains("e"),
                    )
                } else {
                    (false, false)
                }
            };
            let offset = unit.offset;
            let report = |name: &str, e: Box<EvalAltResult>| -> Box<EvalAltResult> {
                format!(
                    "Node #{owner} {name}  {}",
                    diagnostic(offset, e.position(), e)
                )
                .into()
            };
            if startup {
                self.engine
                    .run_ast_with_scope(&mut unit.scope, &unit.ast)
                    .map_err(|e| report("globals", e))?;
            }
            let mut call = |name: &str| -> Out<()> {
                self.engine
                    .call_fn_with_options::<Dynamic>(
                        CallFnOptions::new().eval_ast(false),
                        &mut unit.scope,
                        &unit.ast,
                        name,
                        (),
                    )
                    .map(|_| ())
                    .map_err(|e| report(name, e))
            };
            if startup {
                if unit.start {
                    call("on_start")?;
                }
            } else {
                if inside && !unit.inside && unit.enter {
                    call("on_enter")?;
                }
                if !inside && unit.inside && unit.exit {
                    call("on_exit")?;
                }
                unit.inside = inside;
                if inside && pressed && unit.interact {
                    call("on_interact")?;
                }
                if unit.update {
                    call("update")?;
                }
            }
        }
        Ok(())
    }
    fn run(&mut self, game: &mut Game, input: Option<Input>) -> Result<(), String> {
        {
            let mut h = self.host.lock().map_err(|_| "VM host unavailable")?;
            if let Some(i) = input {
                h.ticks += 1;
                let mut held = std::mem::take(&mut h.previous);
                held.clear();
                held.extend(self.keys.iter().map(|k| k.to_ascii_lowercase()));
                for (k, on) in [
                    ("space", i.jump),
                    ("a", i.movement[0] < 0.),
                    ("d", i.movement[0] > 0.),
                    ("w", i.movement[1] > 0.),
                    ("s", i.movement[1] < 0.),
                ] {
                    if on {
                        held.insert(k.into());
                    }
                }
                h.previous = std::mem::replace(&mut h.held, held);
            }
            h.sound_played = false;
            h.edits = 0;
            std::mem::swap(game, &mut h.game);
        }
        // Always restore the caller's game, including on script errors.
        let result = self.dispatch(input.is_none());
        let mut h = self.host.lock().map_err(|_| "VM host unavailable")?;
        let sync = h.sync();
        std::mem::swap(game, &mut h.game);
        self.score = h.score;
        game.target = h
            .target
            .and_then(|id| game.world(id))
            .map(|m| m.w_axis.truncate());
        let where_ = if input.is_some() { "update" } else { "startup" };
        result.and(sync).map_err(|e| format!("{where_}: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example() -> Scene {
        let mut scene = Scene::default();
        for (name, pos) in [("Cube", [0., 1., 0.]), ("Finish", [0., 0., -6.])] {
            let id = scene.insert(0, name).unwrap();
            scene.get_mut(id).unwrap().position = pos;
        }
        scene
    }

    #[test]
    fn independent_objects_and_edge_events() {
        let mut g = Game::new_scripted(&example());
        let original = g.scene.clone();
        let src = r#"// @node 1
let count=0;
fn on_enter(){count+=1;add_score(10);}
fn on_interact(){add_score(20);}
fn on_exit(){add_score(1);}
fn update(){rotate("@self",0,1,0);}
// @node 2
let count=42;
fn update(){rotate("@self",0,2,0);}"#;
        let mut p = Script::new(src, &mut g).unwrap();
        p.set_keys(&["e".into()]);
        for _ in 0..3 {
            p.tick(&mut g, Input::default()).unwrap();
        }
        assert_eq!(p.score, 30);
        assert_eq!(g.scene.get(1).unwrap().rotation[1], 3.);
        assert_eq!(g.scene.get(2).unwrap().rotation[1], 6.);
        assert_eq!(original.get(1).unwrap().rotation[1], 0.);
        g.teleport(Vec3::new(5., 0., 0.));
        p.tick(&mut g, Input::default()).unwrap();
        assert_eq!(p.score, 31);
        assert!(p.inspect().iter().any(|s| s.contains("count = 42")));
    }
    #[test]
    fn runtime_creation_removal_and_collision() {
        let scene = example();
        let mut g = Game::new_scripted(&scene);
        let mut p = Script::new(
            r#"fn on_start(){create_object("Cube","Box",0,1,0);}
fn update(){if touching("Box","Cube"){destroy("Box");}}"#,
            &mut g,
        )
        .unwrap();
        assert_eq!(g.scene.len(), 3);
        p.tick(&mut g, Input::default()).unwrap();
        assert_eq!(g.scene.len(), scene.len());
        assert!(g.world(3).is_none());
    }
    #[test]
    fn starter_persists_and_wins() {
        let orig = example();
        let mut game = Game::new_scripted(&orig);
        let mut script = Script::new(STARTER, &mut game).unwrap();
        assert_eq!(game.target, Some(Vec3::Y));
        assert_eq!(game.total, 1);
        let input = Input::default();
        script.tick(&mut game, input).unwrap();
        assert!(game.message.contains("Press E"));
        script.set_keys(&["e".to_string()]);
        script.tick(&mut game, input).unwrap();
        assert_eq!(game.collected, 1);
        assert_eq!(script.score, 100);
        assert!(game.scene.get(1).unwrap().rotation[1] > 1.);
        assert_eq!(orig.get(1).unwrap().rotation, [0.; 3]);
        game.teleport(Vec3::new(0., 0., -6.));
        script.tick(&mut game, input).unwrap();
        assert!(game.won);
        assert_eq!(game.message, "Power restored!");
    }

    #[test]
    fn relay_can_be_completed_with_forward_and_e() {
        for with_crates in [false, true] {
            let scene = crate::templates::relay(with_crates);
            let mut game = Game::new_scripted(&scene);
            let mut script = Script::new(STARTER, &mut game).unwrap();
            let input = Input {
                movement: [0., 1.],
                ..Input::default()
            };
            let mut triggered = false;
            for _ in 0..180 {
                if !triggered && game.player.z < 2. {
                    script.set_keys(&["e".into()]);
                    triggered = true;
                } else {
                    script.set_keys(&[]);
                }
                game.tick(input);
                script.tick(&mut game, input).unwrap();
                if game.won {
                    break;
                }
            }
            assert!(game.won);
            assert_eq!(script.score, 100);
        }
    }

    #[test]
    fn harbor_custom_route() {
        let mut game = Game::new_scripted(&crate::world::harbor());
        let mut script = Script::new(HARBOR, &mut game).unwrap();
        script.set_keys(&["c".into()]);
        for index in 0..6 {
            let pos = game.target.expect("current marker");
            game.teleport(pos);
            script.tick(&mut game, Input::default()).unwrap();
            assert_eq!(game.collected, (index + 1).min(5));
        }
        assert_eq!(script.score, 50);
        assert!(game.won);
        let (_, light) = game
            .scene
            .iter()
            .find(|(_, n)| n.name == "Fresnel lens")
            .unwrap();
        assert_eq!(light.color, [0.1, 0.9, 1.]);
    }

    #[test]
    fn unsafe_or_broken_scripts_fail_cleanly() {
        assert!(check("let abc = ;", &example()).is_err());
        assert!(check("fn update(dt) {}", &example()).is_err());
        assert!(check("eval(\"42\");", &example()).is_err());
        let mut game = Game::new_scripted(&example());
        for bad in [
            "fn on_start(){loop {}}",
            "sleep(0);",
            "sleep(0.0);",
            "let f = Fn(\"sleep\"); f.call(0);",
            "let f = Fn(\"sleep\"); f.call(0.0);",
            "target(\"Missing\");",
            "scale(\"Cube\",1,0,1);",
            "position(\"Cube\",false,0,1);",
            "velocity(\"Cube\",1e50,0,1);",
        ] {
            assert!(Script::new(bad, &mut game).is_err(), "Accepted {bad}");
            assert!(game.scene.get(1).is_ok());
        }
        let mut bad = Script::new("fn update(){ loop {} }", &mut game).unwrap();
        assert!(bad.tick(&mut game, Input::default()).is_err());
        assert!(game.scene.get(1).is_ok());
    }

    #[test]
    fn failed_first_update_preserves_the_authored_and_paused_worlds() {
        let scene = example();
        let before = scene.clone();
        let bad = r#"
            fn on_start() { position("Cube", 9, 8, 7); teleport(5, 4, 3); }
            fn update() { target("Missing"); }
        "#;
        assert!(check(bad, &scene).unwrap_err().starts_with("update:"));
        assert_eq!(scene, before);
        let mut game = Game::new_scripted(&scene);
        let mut old = Script::new("fn update(){ add_score(1); }", &mut game).unwrap();
        game.teleport(Vec3::new(3., 2., 1.));
        assert!(reload(bad, &game).is_err());
        assert_eq!(game.player, Vec3::new(3., 2., 1.));
        assert_eq!(game.scene, before);
        old.tick(&mut game, Input::default()).unwrap();
        assert_eq!(old.score, 1);
    }

    #[test]
    fn live_reload_discards_the_trial_tick_and_restarts_globals() {
        let mut paused = Game::new_scripted(&example());
        paused.teleport(Vec3::new(2., 3., 4.));
        paused.won = true;
        let src = r#"
            let n = 0;
            fn on_start() { translate("Cube", 1, 0, 0); }
            fn update() { n += 1; add_score(n); translate("Cube", 2, 0, 0); }
        "#;
        let (mut game, mut program) = reload(src, &paused).unwrap();
        assert!(paused.won && !game.won);
        assert_eq!(paused.player, game.player);
        assert_eq!(paused.sound, game.sound);
        assert_eq!(paused.world(1).unwrap().w_axis.x, 0.);
        assert_eq!(game.world(1).unwrap().w_axis.x, 1.);
        assert_eq!(program.score, 0);
        program.tick(&mut game, Input::default()).unwrap();
        assert_eq!(game.world(1).unwrap().w_axis.x, 3.);
        assert_eq!(program.score, 1);
    }

    #[test]
    fn updates_write_real_runtime_and_press_edges() {
        let mut game = Game::new_scripted(&example());
        let mut script = Script::new(
            r#"
            velocity("Cube", 60, 0, 0);
            fn update(){
                if pressed("e") { add_score(10); }
                if key("space") { add_score(1); }
                position("Finish", world_x("Cube"), 1, 0);
                if touching("Finish", "Cube") { message("ok"); }
            }
        "#,
            &mut game,
        )
        .unwrap();
        let input = Input {
            jump: true,
            ..Input::default()
        };
        script.set_keys(&["e".to_owned()]);
        for _ in 0..4 {
            game.tick(input);
            script.tick(&mut game, input).unwrap();
        }
        assert_eq!(script.score, 14);
        assert_eq!(game.world(2).unwrap().w_axis.x, 4.);
        assert_eq!(game.message, "ok");
        script.set_keys(&[]);
        script.tick(&mut game, Input::default()).unwrap();
        script.set_keys(&["E".into()]);
        script.tick(&mut game, Input::default()).unwrap();
        assert_eq!(script.score, 24);
    }
}
