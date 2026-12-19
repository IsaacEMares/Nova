//! Only Debug sessions run the VM on a worker. A stop keeps the actual Rhai
//! call stack alive while the editor draws and processes input on its own thread.
use super::*;
use rhai::debugger::{DebuggerCommand, DebuggerEvent};
use std::sync::{
    mpsc::{self, Receiver, Sender},
    Arc, Mutex,
};
use std::time::Duration;

pub struct Stop {
    pub line: usize,
    pub owner: Id,
    pub variables: Vec<(String, String)>,
    pub scroll: bool,
}
enum Reply {
    Paused(Stop),
    Ready(Box<Game>, i64),
    Error(String),
}
enum Command {
    Resume(bool, HashSet<usize>),
    Tick(Box<Game>, game::Input, Vec<String>),
}
pub struct Session {
    commands: Sender<Command>,
    replies: Receiver<Reply>,
    pub paused: Option<Stop>,
    pub score: i64,
}
struct State {
    points: HashSet<usize>,
    stepping: bool,
    owner: Id,
    offset: usize,
    last: usize,
    commands: Receiver<Command>,
    replies: Sender<Reply>,
}
#[derive(Clone)]
pub struct Hook(Arc<Mutex<State>>);
impl Hook {
    pub fn unit(&self, owner: Id, offset: usize) {
        let mut s = self.0.lock().unwrap();
        s.owner = owner;
        s.offset = offset;
        s.last = 0;
    }
    #[allow(deprecated)]
    pub fn install(&self, engine: &mut rhai::Engine) {
        let hook = self.clone();
        engine.register_debugger(
            |_, dbg| dbg,
            move |ctx, event, node, _, pos| {
                if matches!(event, DebuggerEvent::Start | DebuggerEvent::Step) && node.is_stmt() {
                    if let Some(row) = pos.line() {
                        let mut s = hook.0.lock().unwrap();
                        let line = s.offset + row;
                        if line != s.last && (s.stepping || s.points.contains(&line)) {
                            let variables = ctx
                                .scope()
                                .iter_raw()
                                .take(128)
                                .map(|(k, _, v)| {
                                    let repr = if v.is_array() || v.is_map() {
                                        v.type_name().to_string()
                                    } else {
                                        v.to_string().chars().take(120).collect()
                                    };
                                    (k.to_owned(), repr)
                                })
                                .collect();
                            s.replies
                                .send(Reply::Paused(Stop {
                                    line,
                                    owner: s.owner,
                                    variables,
                                    scroll: true,
                                }))
                                .map_err(|_| "Stopped")?;
                            match s.commands.recv() {
                                Ok(Command::Resume(step, points)) => {
                                    s.stepping = step;
                                    s.points = points;
                                }
                                _ => return Err("Stopped".into()),
                            }
                        }
                        s.last = line;
                    }
                }
                Ok(DebuggerCommand::StepInto)
            },
        );
    }
}
impl Session {
    pub fn start(source: String, g: &mut Game, points: HashSet<usize>) -> Result<Self, String> {
        let (commands, rx) = mpsc::channel();
        let (tx, replies) = mpsc::channel();
        let hook = Hook(Arc::new(Mutex::new(State {
            stepping: points.is_empty(),
            points,
            owner: 0,
            offset: 0,
            last: 0,
            commands: rx,
            replies: tx.clone(),
        })));
        let mut game = Box::new(std::mem::replace(g, Game::new_scripted(&Scene::default())));
        std::thread::Builder::new()
            .name("Nova debugger".into())
            .stack_size(8 * 1024 * 1024)
            .spawn(move || {
                let mut vm = match script::Script::with_hook(&source, &mut game, Some(hook.clone()))
                {
                    Ok(vm) => vm,
                    Err(e) => {
                        let _ = tx.send(Reply::Error(e));
                        return;
                    }
                };
                loop {
                    if tx.send(Reply::Ready(game, vm.score)).is_err() {
                        break;
                    }
                    let cmd = hook.0.lock().unwrap().commands.recv();
                    let Ok(Command::Tick(next, input, keys)) = cmd else {
                        break;
                    };
                    game = next;
                    vm.set_keys(&keys);
                    if let Err(e) = vm.tick(&mut game, input) {
                        let _ = tx.send(Reply::Error(e));
                        break;
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        let mut session = Self {
            commands,
            replies,
            paused: None,
            score: 0,
        };
        session.receive(g)?;
        Ok(session)
    }
    fn receive(&mut self, g: &mut Game) -> Result<(), String> {
        match self.replies.recv_timeout(Duration::from_secs(5)) {
            Ok(Reply::Ready(game, score)) => {
                *g = *game;
                self.score = score;
                self.paused = None;
            }
            Ok(Reply::Paused(info)) => self.paused = Some(info),
            Ok(Reply::Error(e)) => return Err(e),
            Err(_) => return Err("The debug worker stopped responding".into()),
        }
        Ok(())
    }
    pub fn tick(
        &mut self,
        g: &mut Game,
        input: game::Input,
        keys: Vec<String>,
    ) -> Result<(), String> {
        let next = Box::new(std::mem::replace(g, Game::new_scripted(&Scene::default())));
        self.commands
            .send(Command::Tick(next, input, keys))
            .map_err(|_| "Debugger stopped")?;
        self.receive(g)
    }
    fn resume(&mut self, g: &mut Game, step: bool, points: HashSet<usize>) -> Result<(), String> {
        self.commands
            .send(Command::Resume(step, points))
            .map_err(|_| "Debugger stopped")?;
        self.receive(g)
    }
}
impl App {
    pub fn debug_paused(&self) -> bool {
        self.ws
            .debugger
            .as_ref()
            .is_some_and(|s| s.paused.is_some())
    }
    pub fn debug_panel(&mut self, ui: &mut Ui) {
        let mut action = None;
        let mut stop = ui.input(|i| i.key_pressed(Key::Escape));
        let state = self.ws.debugger.as_mut().unwrap().paused.as_mut().unwrap();
        Frame::new().fill(PANEL).inner_margin(12).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(
                    GOLD,
                    RichText::new(format!("Paused   /   Line {}", state.line)).strong(),
                );
                let owner = self
                    .scene
                    .get(state.owner)
                    .map_or("Scene", |n| n.name.as_str());
                if state.owner == 0 {
                    ui.label(format!("{}   /   Scene", self.name));
                } else {
                    ui.label(format!("{}   •   #{}", owner, state.owner));
                }
                ui.separator();
                if ui.add(accent("Continue   F5")).clicked() || ui.input(|i| i.key_pressed(Key::F5))
                {
                    action = Some(false);
                }
                if ui.button("Step   F10").clicked() || ui.input(|i| i.key_pressed(Key::F10)) {
                    action = Some(true);
                }
                if ui.button("Stop   Esc").clicked() {
                    stop = true;
                }
                if ui.button("Clear breakpoints").clicked() {
                    self.ws.breakpoints.clear();
                }
            });
        });
        SidePanel::right("watch")
            .default_width(275.)
            .frame(panels::panel())
            .show_inside(ui, |ui| {
                ui.heading("Variables");
                ui.separator();
                ScrollArea::vertical().show(ui, |ui| {
                    if state.variables.is_empty() {
                        ui.colored_label(MUTED, "No variables in scope yet.");
                    }
                    for (name, value) in &state.variables {
                        ui.horizontal_wrapped(|ui| {
                            ui.colored_label(MINT, RichText::new(name).monospace());
                            ui.monospace(value);
                        });
                    }
                });
            });
        ScrollArea::both().id_salt("paused source").show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.;
            let focus = std::mem::take(&mut state.scroll);
            for (i, line) in self.ws.source.lines().enumerate() {
                let row = i + 1;
                let current = row == state.line;
                let set = self.ws.breakpoints.contains(&row);
                let (r, resp) = ui.allocate_exact_size(
                    vec2(
                        ui.available_width()
                            .max(80. + line.chars().count() as f32 * 9.),
                        21.,
                    ),
                    Sense::click(),
                );
                if current && focus {
                    resp.scroll_to_me(Some(Align::Center));
                }
                if resp.clicked() {
                    if set {
                        self.ws.breakpoints.remove(&row);
                    } else {
                        self.ws.breakpoints.insert(row);
                    }
                }
                if !ui.is_rect_visible(r) {
                    continue;
                }
                let p = ui.painter();
                if current {
                    p.rect_filled(r, 3., Color32::from_rgb(71, 60, 39));
                }
                if set {
                    p.circle_filled(r.left_center() + vec2(12., 0.), 4., CORAL);
                }
                p.text(
                    r.left_center() + vec2(57., 0.),
                    Align2::RIGHT_CENTER,
                    row,
                    FontId::monospace(13.),
                    if current { GOLD } else { MUTED },
                );
                let galley = ui.fonts(|f| f.layout_job(code::highlight(line)));
                let pos = r.left_center() + vec2(74., -galley.size().y * 0.5);
                p.galley(pos, galley, Color32::WHITE);
            }
        });
        if stop {
            self.stop(ui.ctx());
            return;
        }
        if let Some(step) = action {
            self.elapsed = 0.;
            self.prev = Instant::now();
            let g = self.game.as_mut().unwrap();
            match self
                .ws
                .debugger
                .as_mut()
                .unwrap()
                .resume(g, step, self.ws.breakpoints.clone())
            {
                Err(e) => self.script_error(e),
                Ok(()) => {
                    self.playcam.pivot = g.player + Vec3::Y;
                    ui.ctx().request_repaint();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn breakpoint_steps_preserve_locals_and_resume_once() {
        let mut g = Game::new_scripted(&blank());
        let src =
            "let count=0;\nfn update(){\n let bonus=2;\n count+=bonus;\n add_score(count);\n}";
        let mut s = Session::start(src.into(), &mut g, HashSet::from([4])).unwrap();
        assert!(s.paused.is_none());
        s.tick(&mut g, Default::default(), vec![]).unwrap();
        let p = s.paused.as_ref().expect("stop at assignment");
        assert_eq!(p.line, 4);
        assert!(p.variables.contains(&("bonus".into(), "2".into())));
        s.resume(&mut g, true, HashSet::new()).unwrap();
        assert_eq!(s.paused.as_ref().unwrap().line, 5);
        s.resume(&mut g, false, HashSet::new()).unwrap();
        assert_eq!(s.score, 2);
        s.tick(&mut g, Default::default(), vec![]).unwrap();
        assert_eq!(s.score, 6);
    }
    #[test]
    fn failing_statement_reports_file_line_after_resume() {
        let mut g = Game::new_scripted(&blank());
        let src = "// test\n// @node 2\nfn on_start(){\n missing_fn();\n}";
        let mut s = Session::start(src.into(), &mut g, HashSet::from([4])).unwrap();
        assert_eq!(s.paused.as_ref().unwrap().line, 4);
        let err = s.resume(&mut g, false, HashSet::new()).unwrap_err();
        assert!(err.contains("Document line 4"), "{err}");
        let err = script::check("// test\n// @node 2\nlet = 3;", &blank()).unwrap_err();
        assert!(err.contains("Document line 3"), "{err}");
    }
    #[test]
    fn object_breakpoints_map_to_document_lines() {
        let mut g = Game::new_scripted(&blank());
        let src = "// scene\n// @node 2\nfn on_start(){\n message(\"ok\");\n}";
        let mut s = Session::start(src.into(), &mut g, HashSet::from([4])).unwrap();
        let p = s.paused.as_ref().unwrap();
        assert_eq!((p.owner, p.line), (2, 4));
        s.resume(&mut g, false, HashSet::new()).unwrap();
        assert_eq!(g.message, "ok");
    }
}
