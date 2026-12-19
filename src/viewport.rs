use super::*;
use camera::{gizmo, screen};
impl App {
    fn actions(&mut self, ctx: &Context) {
        if self.dialog != Dialog::None {
            return;
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::S)) {
            self.dialog = Dialog::Save;
            return;
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::O)) {
            self.dialog = Dialog::Open;
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::F5)) {
            self.play();
            return;
        }
        if ctx.wants_keyboard_input() {
            return;
        }
        ctx.input(|i| {
            let key = |k| i.key_pressed(k);
            if i.modifiers.command {
                if key(Key::Z) {
                    self.undo(i.modifiers.shift)
                }
                if key(Key::Y) {
                    self.undo(true)
                }
                if key(Key::D) {
                    self.duplicate()
                }
                if key(Key::S) {
                    self.dialog = Dialog::Save
                }
                if key(Key::O) {
                    self.dialog = Dialog::Open
                }
            } else {
                if key(Key::F5) {
                    self.play();
                }
                if key(Key::W) {
                    self.ws.tool = 0
                }
                if key(Key::E) {
                    self.ws.tool = 1
                }
                if key(Key::R) {
                    self.ws.tool = 2
                }
                if key(Key::Delete) {
                    self.delete()
                }
                if key(Key::F) {
                    self.focus()
                }
                if key(Key::Home) {
                    self.cam = Camera::default()
                }
                if key(Key::Escape) {
                    self.selected = 0;
                }
            }
        });
    }
    fn simulate(&mut self, ctx: &Context, dt: f32) {
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.stop(ctx);
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::R)) {
            self.play();
            return;
        }
        if !self.ws.problem.is_empty() || self.game.as_ref().is_some_and(|g| g.won) {
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::P)) {
            self.paused = !self.paused;
            return;
        }
        let g = self.game.as_mut().unwrap();
        if self.paused || g.won {
            return;
        }
        let cam = &mut self.playcam;
        let [fw, left, back, right, up] = self.ws.controls.keys();
        let (movement, jump) = ctx.input(|i| {
            let held = |k| if i.key_down(k) { 1. } else { 0. };
            cam.yaw += dt * 2.4 * (held(Key::ArrowRight) - held(Key::ArrowLeft));
            cam.pitch =
                (cam.pitch + dt * (held(Key::ArrowDown) - held(Key::ArrowUp))).clamp(-0.1, 1.38);
            (
                [held(right) - held(left), held(fw) - held(back)],
                i.key_down(up) || i.key_pressed(up),
            )
        });
        self.queued_jump |= jump;
        self.elapsed += dt;
        self.playtime += dt;
        let start = g.player;
        if self.program.is_some() || self.ws.debugger.is_some() {
            ctx.input(|i| {
                for key in &i.keys_down {
                    self.ws.pending.insert(key.name().to_ascii_lowercase());
                }
                for event in &i.events {
                    if let Event::Key {
                        key, pressed: true, ..
                    } = event
                    {
                        self.ws.pending.insert(key.name().to_ascii_lowercase());
                    }
                }
            });
        }
        while self.elapsed >= DT && !g.won {
            let input = game::Input {
                movement,
                jump: self.queued_jump,
                yaw: cam.yaw,
            };
            g.tick(input);
            if self.program.is_some() || self.ws.debugger.is_some() {
                let keys = self.ws.pending.drain().collect::<Vec<_>>();
                let result = if let Some(d) = &mut self.ws.debugger {
                    let r = d.tick(g, input, keys);
                    if d.paused.is_some() {
                        self.elapsed = 0.;
                        self.queued_jump = false;
                        return;
                    }
                    r
                } else {
                    let s = self.program.as_mut().unwrap();
                    s.set_keys(&keys);
                    s.tick(g, input)
                };
                if let Err(e) = result {
                    self.script_error(e);
                    return;
                }
                if self.elapsed >= 2. * DT {
                    ctx.input(|i| {
                        for key in &i.keys_down {
                            self.ws.pending.insert(key.name().to_ascii_lowercase());
                        }
                    });
                }
            }
            self.queued_jump = jump;
            self.elapsed -= DT;
        }
        let d = (g.player - start) * Vec3::new(1., 0., 1.);
        if d.length() > 0.001 && d.length() < 2.0 {
            self.phase += d.length() * 2.9;
            self.heading = d.x.atan2(-d.z);
        } else if movement == [0., 0.] {
            self.phase = 0.;
        }
        cam.pivot = g.player + Vec3::Y * 1.1;
    }
    fn bottom(&mut self, ctx: &Context) {
        TopBottomPanel::bottom("status").exact_height(31.).frame(Frame::new().fill(BAR).inner_margin(Margin::symmetric(14,0))).show(ctx,|ui|{
 ui.horizontal_centered(|ui|{
 let (rect,_) = ui.allocate_exact_size(vec2(8.,8.), Sense::hover());ui.painter().circle_filled(rect.center(),3.,MINT);
 ui.add_sized([ui.available_width().min(390.)*0.75,22.],Label::new(RichText::new(&self.status).size(12.).color(MUTED)).truncate()).on_hover_text(&self.status);
 ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
 if ui.small_button("Controls").clicked(){self.dialog=Dialog::Help;}
 ui.add_space(8.);
 let info = match self.ws.tab {
     Tab::Code => format!("Rhai    •    {} lines    •    {:.1} KiB    •    F5   Play", self.ws.source.lines().count(), self.ws.source.len() as f32 / 1024.),
     Tab::Assets => format!("{} nodes    •    PNG, JPG, GLB    •    F5   Play", self.scene.len()),
     Tab::Scene => {
         let fps = self.frames.fps();
         let rate = if !self.animating() { "Idle".to_owned() } else if fps > 0. { format!("{fps:.0} fps") } else { "Starting".to_owned() };
         format!("{}    •    {}x MSAA    •    {} nodes    •    {} instances    •    {rate}",self.renderer.adapter,self.renderer.samples,self.scene.len(),self.batch.visible+self.batch.effects_count)
     }
 };
 ui.label(RichText::new(info).size(12.).color(MUTED));
 });
 });});
    }
    fn view(&mut self, ui: &mut Ui) {
        let playing = self.game.is_some();
        if !playing {
            Frame::new()
                .fill(PANEL)
                .inner_margin(Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if ui.available_width() > 620. {
                            ui.label(RichText::new("3D View").strong());
                            ui.separator();
                        }
                        let modes = ["Move", "Rotate", "Scale"];
                        if ui.available_width() > 555. {
                            for (i, name) in modes.iter().enumerate() {
                                ui.selectable_value(&mut self.ws.tool, i, *name)
                                    .on_hover_text(
                                        ["W  /  Move", "E  /  Rotate", "R  /  Scale"][i],
                                    );
                            }
                            ui.toggle_value(&mut self.ws.snap, "Snap")
                                .on_hover_text("0.5 m, 15 degrees, 0.1 scale");
                        } else {
                            ui.menu_button(modes[self.ws.tool], |ui| {
                                for (i, label) in modes.iter().enumerate() {
                                    ui.selectable_value(&mut self.ws.tool, i, *label);
                                }
                                ui.checkbox(&mut self.ws.snap, "Snap");
                            });
                        }
                        ui.separator();
                        ui.menu_button("Lighting", |ui| {
                            ui.set_width(233.);
                            self.lighting(ui);
                        });
                        ui.menu_button("Render", |ui| {
                            ui.label("3D resolution");
                            for (index, scale) in ["Native 100%", "Balanced 80%", "Fast 65%"]
                                .iter()
                                .enumerate()
                            {
                                ui.selectable_value(&mut self.ws.quality, index, *scale);
                            }
                            ui.checkbox(&mut self.stats, "Show frame stats");
                            ui.checkbox(&mut self.ws.guide_grid, "Reference grid");
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.available_width() > 85. && ui.small_button("Reset view").clicked()
                            {
                                self.cam = Camera::default();
                            }
                            if ui.available_width() > 70.
                                && ui
                                    .add_enabled(
                                        self.selected > 0,
                                        Button::new("Frame   F").small(),
                                    )
                                    .clicked()
                            {
                                self.focus()
                            }
                        });
                    });
                });
        }
        let r = ui.available_rect_before_wrap();
        if r.width() < 3. || r.height() < 3. {
            return;
        }
        let resp = ui.allocate_rect(r, Sense::click_and_drag());
        let p = ui.painter_at(r);
        let (delta, shift, scroll, cursor, press, down) = ui.input(|i| {
            (
                i.pointer.delta(),
                i.modifiers.shift,
                i.smooth_scroll_delta.y,
                i.pointer.hover_pos(),
                i.pointer.primary_pressed(),
                i.pointer.primary_down(),
            )
        });
        let mut dropping = None;
        if !playing {
            self.ws.viewport = Some(r);
            if resp.secondary_clicked() {
                self.ws.context_site = resp
                    .interact_pointer_pos()
                    .map(|pt| placement::pointer(&self.scene, &self.rt, &self.cam, r, pt, true));
            }
            resp.context_menu(|ui| {
                ui.strong("Add here");
                self.add_menu(ui, self.ws.context_site);
            });
            if let (Some(item), Some(pt)) = (resp.dnd_hover_payload::<assets::Asset>(), cursor) {
                let site = placement::pointer(&self.scene, &self.rt, &self.cam, r, pt, true);
                let (hint, valid) = if item.texture() {
                    match self.scene.get(site.hit) {
                        Ok(n) if assets::paintable(n) => (format!("Apply to {}", n.name), true),
                        _ => ("Drop on a mesh".into(), false),
                    }
                } else {
                    (format!("Place {}", item.label()), true)
                };
                dropping = Some((pt, hint, valid));
                if resp.dnd_release_payload::<assets::Asset>().is_some() {
                    if let Err(e) = self.apply_asset(&item, Some(site)) {
                        self.status = e;
                    }
                }
            }
        }
        let cam = if playing {
            &mut self.playcam
        } else {
            &mut self.cam
        };
        let (m, eye) = cam.matrix(r.aspect_ratio(), self.game.as_ref());
        let mut overlay = None;
        if !playing {
            if let Some(model) = self.rt.world(self.selected) {
                let mut hidden = p.clone();
                hidden.set_opacity(0.);
                overlay = gizmo(&hidden, r, m, model, eye, cursor, self.ws.tool);
            }
        }
        if !down || playing {
            self.axis = None
        }
        if resp.hovered() && press {
            self.axis = overlay;
            self.ws.residual = 0.;
        }
        if resp.hovered() && scroll != 0. {
            cam.dist = (cam.dist * (-scroll * 0.003).exp()).clamp(
                if playing { 2.0 } else { 0.35 },
                if playing { 15.0 } else { 165.0 },
            );
        }
        if resp.dragged() {
            if let Some((axis, dir)) = self.axis {
                let mut amount = match self.ws.tool {
                    1 => delta.dot(dir.normalized()) * 0.85,
                    2 => delta.dot(dir.normalized()) * 0.015,
                    _ => delta.dot(dir) / dir.length_sq().max(0.00001),
                };
                if self.ws.snap || ui.input(|i| i.modifiers.ctrl) {
                    let step = [0.5, 15., 0.1][self.ws.tool];
                    self.ws.residual += amount;
                    amount = (self.ws.residual / step).trunc() * step;
                    self.ws.residual -= amount;
                } else {
                    self.ws.residual = 0.;
                }
                let parent = self.scene.get(self.selected).map_or(0, |n| n.parent);
                let inv = self.rt.world(parent).unwrap_or(Mat4::IDENTITY).inverse();
                let dv = inv.transform_vector3([Vec3::X, Vec3::Y, Vec3::Z][axis] * amount);
                if amount != 0. && dv.is_finite() {
                    self.record();
                    if let Ok(n) = self.scene.get_mut(self.selected) {
                        match self.ws.tool {
                            1 => n.rotation[axis] = (n.rotation[axis] + amount) % 360.,
                            2 => n.scale[axis] = (n.scale[axis] + amount).clamp(0.001, 10000.),
                            _ => n.position = (Vec3::from(n.position) + dv).into(),
                        }
                    }
                    self.rebake();
                }
            } else if !playing && (shift || resp.dragged_by(PointerButton::Middle)) {
                cam.pan(delta, r.height());
            } else if !playing || !self.paused {
                cam.orbit(delta);
                if playing {
                    cam.pitch = cam.pitch.clamp(-0.1, 1.38);
                }
            }
        } else if !playing && resp.clicked() && overlay.is_none() {
            if let Some(pt) = resp.interact_pointer_pos() {
                let target = placement::pointer(&self.scene, &self.rt, &self.cam, r, pt, false).hit;
                self.select(target);
                if resp.double_clicked() {
                    self.focus()
                }
            }
        }
        if overlay.is_some() || self.axis.is_some() {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }
        let t = if playing {
            self.playtime
        } else {
            self.clock.elapsed().as_secs_f32()
        };
        let begin = Instant::now();
        if let Some(g) = &self.game {
            self.batch.gather(&g.scene, g.matrices(), 0, t, m);
            if g.player.distance(eye) > 1.2 {
                self.batch.avatar(g, self.phase.sin(), self.heading);
            }
        } else {
            self.batch
                .gather(&self.scene, self.rt.matrices(), self.selected, t, m);
        }
        self.batch.finish();
        let prepare = begin.elapsed().as_secs_f32() * 1000.;
        let submit = Instant::now();
        let wh = [r.width(), r.height()].map(|sz| {
            (sz * ui.ctx().pixels_per_point() * [1.0, 0.80, 0.65][self.ws.quality])
                .round()
                .clamp(2., 4096.) as u32
        });
        let id = self.renderer.render(wh, &self.batch, m, eye, t);
        let submitted = submit.elapsed().as_secs_f32() * 1000.;
        p.image(
            id,
            r,
            Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
            Color32::WHITE,
        );
        if let Some((pt, hint, valid)) = dropping {
            let color = if valid { MINT } else { CORAL };
            p.rect_stroke(r, 0., Stroke::new(2_f32, color), StrokeKind::Inside);
            p.circle_stroke(pt, 7., Stroke::new(2_f32, color));
            let text = hint.chars().take(35).collect::<String>();
            let boxr = Rect::from_center_size(
                pos2(
                    (pt.x + 10.).clamp(r.left() + 116., r.right().max(r.left() + 232.) - 116.),
                    (pt.y - 28.).max(r.top() + 16.),
                ),
                vec2(230., 27.),
            );
            p.rect_filled(boxr, 5., BAR);
            p.text(
                boxr.center(),
                Align2::CENTER_CENTER,
                text,
                FontId::proportional(12.),
                color,
            );
        }
        if self.stats {
            let draws =
                self.batch.counts.iter().filter(|&&n| n > 0).count() + self.batch.models.len();
            self.frames.draw(
                &p,
                r.min + vec2(15., if playing { 116. } else { 16. }),
                [if playing { self.tick_ms } else { 0. }, prepare, submitted],
                wh,
                draws,
            );
        }
        if playing {
            self.hud(ui, r, m);
        } else {
            if self.ws.guide_grid {
                camera::grid(&p, r, m, self.cam.pivot);
            }
            if let Some(model) = self.rt.world(self.selected) {
                gizmo(&p, r, m, model, eye, cursor, self.ws.tool);
            }
            let w = (r.width() - 20.).min(410.);
            let hint = Rect::from_center_size(r.center_bottom() - vec2(0., 24.), vec2(w, 28.));
            p.rect_filled(hint, 8., Color32::from_rgba_unmultiplied(21, 30, 43, 210));
            p.text(
                hint.center(),
                Align2::CENTER_CENTER,
                if w > 332. {
                    "Drag to orbit     •     Shift + drag to pan     •     Scroll to zoom"
                } else {
                    "Drag to orbit    •    Scroll to zoom"
                },
                FontId::proportional(12.5),
                Color32::WHITE,
            );
        }
    }
    fn hud(&mut self, ui: &mut Ui, r: Rect, m: Mat4) {
        let g = self.game.as_ref().unwrap();
        let p = ui.painter_at(r);
        let bg = Color32::from_rgba_unmultiplied(12, 25, 43, 226);
        let panel = Rect::from_min_size(r.min + vec2(20., 19.), vec2(332., 80.));
        p.rect_filled(panel, 13., bg);
        let t = panel.min;
        p.text(
            t + vec2(18., 22.),
            Align2::LEFT_CENTER,
            self.name
                .to_uppercase()
                .chars()
                .take(20)
                .collect::<String>(),
            FontId::proportional(13.),
            MINT,
        );
        p.text(
            t + vec2(18., 54.),
            Align2::LEFT_CENTER,
            g.message.chars().take(50).collect::<String>(),
            FontId::proportional(if g.message.chars().count() > 29 {
                13.
            } else {
                17.
            }),
            Color32::WHITE,
        );
        p.text(
            panel.right_top() + vec2(-16., 22.),
            Align2::RIGHT_CENTER,
            if g.total == 0 {
                self.program
                    .as_ref()
                    .map(|s| s.score)
                    .or_else(|| self.ws.debugger.as_ref().map(|s| s.score))
                    .map_or(String::new(), |score| format!("Score   {score}"))
            } else {
                format!("♦   {} / {}", g.collected, g.total)
            },
            FontId::proportional(17.),
            GOLD,
        );
        if let Some(goal) = g.target {
            if !g.won {
                let v = goal - g.player;
                let a = v.x.atan2(-v.z) - self.playcam.yaw;
                let pt = screen(m, r, goal + Vec3::Y * 1.15)
                    .filter(|pt| r.shrink(70.).contains(*pt))
                    .unwrap_or_else(|| {
                        let d = vec2(a.sin(), -a.cos());
                        r.center()
                            + d * (r.width() * 0.42 / d.x.abs()).min(r.height() * 0.35 / d.y.abs())
                    });
                let boxr = Rect::from_center_size(pt, vec2(58., 25.));
                p.rect_filled(boxr, 12., bg);
                p.text(
                    pt,
                    Align2::CENTER_CENTER,
                    format!("{:.0} m", v.length()),
                    FontId::proportional(14.),
                    GOLD,
                );
                let b = boxr.center_bottom() + vec2(0., 3.);
                p.add(Shape::convex_polygon(
                    vec![b - vec2(5., 0.), b + vec2(5., 0.), b + vec2(0., 6.)],
                    GOLD,
                    Stroke::NONE,
                ));
            }
        }
        let failed = !self.ws.problem.is_empty();
        let restart = failed || g.won;
        if restart || self.paused {
            let boxr = Rect::from_center_size(r.center(), vec2(350., 124.));
            p.rect_filled(boxr, 14., bg);
            p.text(
                boxr.center() - vec2(0., 17.),
                Align2::CENTER_CENTER,
                if !self.ws.problem.is_empty() {
                    "Script stopped"
                } else if g.won {
                    "Run complete!"
                } else {
                    "Paused"
                },
                FontId::proportional(31.),
                MINT,
            );
            p.text(
                boxr.center() + vec2(0., 22.),
                Align2::CENTER_CENTER,
                if failed {
                    "R  /  Restart       Esc  /  Exit".into()
                } else if g.won {
                    format!("Time  {:.1}s       R  /  Play again", self.playtime)
                } else {
                    "P  /  Resume".into()
                },
                FontId::proportional(16.),
                Color32::WHITE,
            );
        }
        if !self.ws.problem.is_empty() {
            p.text(
                r.center() + vec2(0., 96.),
                Align2::CENTER_CENTER,
                self.ws.problem.chars().take(82).collect::<String>(),
                FontId::monospace(13.),
                CORAL,
            );
        }
        let hint = Rect::from_center_size(r.center_bottom() - vec2(0., 37.), vec2(700., 37.));
        p.rect_filled(hint, 10., bg);
        let action = if restart {
            "Esc   Exit"
        } else if self.paused {
            "P   Resume"
        } else {
            "P   Pause"
        };
        p.text(
            hint.center(),
            Align2::CENTER_CENTER,
            format!(
                "{}      •      Drag or arrows   Look      •      R   Restart      •      {action}",
                self.ws.controls.hint()
            ),
            FontId::proportional(13.5),
            Color32::WHITE,
        );
        let button = |i: f32, text: &str| {
            let rect =
                Rect::from_min_size(r.right_top() + vec2(-106. - i * 94., 20.), vec2(86., 32.));
            let b = ui.interact(rect, egui::Id::new(("hud", i as u32)), Sense::click());
            p.rect_filled(rect, 8., if b.hovered() { BLOCK } else { bg });
            p.text(
                rect.center(),
                Align2::CENTER_CENTER,
                text,
                FontId::proportional(14.),
                Color32::WHITE,
            );
            b.clicked()
        };
        if button(0., if self.player { "Exit" } else { "■   Stop" }) {
            self.stop(ui.ctx());
            return;
        }
        if button(
            1.,
            if restart {
                "Restart"
            } else if self.paused {
                "Resume"
            } else {
                "Pause"
            },
        ) {
            if restart {
                self.play();
                return;
            }
            self.paused = !self.paused;
        }
        if !self.player && self.program.is_some() && button(3., "Edit script") {
            self.ws.live = true;
            self.paused = true;
        }
        if button(2., if self.sound { "Mute" } else { "Unmute" }) {
            self.sound = !self.sound;
            self.game.as_mut().unwrap().sound = self.sound;
        }
    }
    fn animating(&self) -> bool {
        self.dialog == Dialog::None
            && !self.ws.live
            && !self.debug_paused()
            && match &self.game {
                Some(game) => !self.paused && !game.won && self.ws.problem.is_empty(),
                None => self.ws.tab != Tab::Code,
            }
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        if ctx.input(|i| i.key_pressed(Key::F3)) {
            self.stats = !self.stats;
        }
        let interval = self.prev.elapsed().as_secs_f32();
        let dt = interval.min(0.12);
        self.prev = Instant::now();
        self.frames.sample(interval, self.animating());
        if self.capture.is_none()
            && ctx.input(|i| i.viewport().close_requested())
            && self.dirty
            && !self.allow_close
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.dialog = Dialog::Close;
        }
        let down = ctx.input(|i| i.pointer.primary_down());
        if !down || !self.held {
            self.recorded = false
        }
        self.held = down;
        if self.game.is_some() {
            if self.dialog == Dialog::None && !self.ws.live && !self.debug_paused() {
                let t = Instant::now();
                self.simulate(ctx, dt);
                self.tick_ms = t.elapsed().as_secs_f32() * 1000.0;
            }
        } else {
            if self.dialog == Dialog::None {
                let files = ctx.input(|i| i.raw.dropped_files.clone());
                for file in files {
                    if let Some(p) = file.path {
                        if let Err(e) = self.drop_asset(&p, ctx.input(|i| i.pointer.hover_pos())) {
                            self.status = e;
                        }
                    }
                }
            }
            self.actions(ctx);
            self.top(ctx);
            self.tabs(ctx);
            self.bottom(ctx);
            self.hierarchy(ctx);
            self.inspector(ctx);
            if self.ws.tab == Tab::Assets && self.game.is_none() {
                self.assets(ctx);
            }
        }
        if self.ws.live || (self.game.is_none() && self.ws.tab == Tab::Code) {
            self.output(ctx);
        }
        CentralPanel::default()
            .frame(Frame::new().fill(BAR))
            .show(ctx, |ui| {
                if self.debug_paused() {
                    self.debug_panel(ui)
                } else if self.ws.live || (self.game.is_none() && self.ws.tab == Tab::Code) {
                    self.code(ui)
                } else {
                    self.view(ui)
                }
            });
        self.modal(ctx);
        self.counter = self.counter.wrapping_add(1);
        if let Some(p) = &self.capture {
            // Allow the timing graph to fill before capturing a stats preview.
            let warmup = if self.stats { 125 } else { 0 };
            snapshot(ctx, p, self.counter.saturating_sub(warmup))
        }
        if !self.animating() && self.capture.is_none() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        } else {
            ctx.request_repaint();
        }
    }
}
