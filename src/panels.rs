use super::*;
const TEXT: Color32 = Color32::from_rgb(222, 228, 239);
const FIELD: Color32 = Color32::from_rgb(24, 28, 36);
pub fn theme(ctx: &Context) {
    let mut s = (*ctx.style()).clone();
    let v = &mut s.visuals;
    v.panel_fill = PANEL;
    v.window_fill = PANEL;
    v.faint_bg_color = FIELD;
    v.extreme_bg_color = FIELD;
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = Color32::from_rgb(34, 83, 82);
    v.selection.stroke = Stroke::new(1_f32, MINT);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1_f32, LINE);
    for state in [
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
    ] {
        state.corner_radius = CornerRadius::same(5);
        state.bg_stroke = Stroke::NONE;
        state.fg_stroke.color = TEXT;
    }
    v.widgets.inactive.bg_fill = FIELD;
    v.widgets.inactive.weak_bg_fill = BLOCK;
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(61, 72, 87);
    v.widgets.active.weak_bg_fill = Color32::from_rgb(36, 79, 85);
    v.window_stroke = Stroke::new(1_f32, LINE);
    s.spacing.interact_size.y = 25.;
    s.spacing.item_spacing = vec2(6., 6.);
    s.spacing.button_padding = vec2(9., 4.);
    for style in [TextStyle::Button, TextStyle::Body] {
        s.text_styles.insert(style, FontId::proportional(13.5));
    }
    ctx.set_style(s);
}
pub fn accent(txt: &str) -> Button<'_> {
    Button::new(
        RichText::new(txt)
            .strong()
            .color(Color32::from_rgb(14, 34, 37)),
    )
    .fill(MINT)
}
pub fn panel() -> Frame {
    Frame::new()
        .fill(PANEL)
        .inner_margin(Margin::symmetric(12, 12))
}
fn label(ui: &mut Ui, t: &str) {
    ui.label(RichText::new(t).color(MUTED).size(11.).strong());
}
fn icon(p: &Painter, pt: Pos2, c: Color32, kind: &str) {
    let f = |x, y| pt + vec2(x, y);
    let s = Stroke::new(1.3_f32, c);
    match kind {
        "Group" => {
            p.add(Shape::line(
                vec![
                    f(-7., -5.),
                    f(-2., -5.),
                    f(0., -3.),
                    f(7., -3.),
                    f(7., 5.),
                    f(-7., 5.),
                    f(-7., -5.),
                ],
                s,
            ));
        }
        "Pickup" => {
            p.add(Shape::convex_polygon(
                vec![f(-5., -1.), f(0., -7.), f(5., -1.), f(0., 7.)],
                c,
                s,
            ));
        }
        "Goal" | "Spawn" | "Sphere" => {
            p.circle_stroke(pt, 5.7, s);
            p.circle_filled(pt, 2., c);
        }
        _ => {
            p.add(Shape::closed_line(
                vec![
                    f(0., -7.),
                    f(6., -4.),
                    f(6., 3.),
                    f(0., 7.),
                    f(-6., 3.),
                    f(-6., -4.),
                ],
                s,
            ));
            p.add(Shape::line(vec![f(-6., -4.), pt, f(6., -4.)], s));
            p.line_segment([pt, f(0., 7.)], s);
        }
    }
}
struct Branch(Id);
fn can_parent(scene: &Scene, src: Id, mut parent: Id) -> bool {
    while parent != 0 {
        if parent == src {
            return false;
        }
        let Ok(node) = scene.get(parent) else {
            return false;
        };
        parent = node.parent;
    }
    true
}
impl App {
    pub fn top(&mut self, ctx: &Context) {
        TopBottomPanel::top("tools")
            .exact_height(52.)
            .frame(
                Frame::new()
                    .fill(BAR)
                    .inner_margin(Margin::symmetric(14, 0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(24., 30.), Sense::hover());
                    let p = ui.painter();
                    let o = r.center();
                    for i in [1., 0., -1.] {
                        let t = o + vec2(0., i * 6.);
                        p.add(Shape::convex_polygon(
                            vec![
                                t - vec2(12., 0.),
                                t - vec2(0., 6.),
                                t + vec2(12., 0.),
                                t + vec2(0., 6.),
                            ],
                            if i < 0. {
                                MINT
                            } else {
                                Color32::from_rgb(50, 140, 137)
                            },
                            Stroke::new(1_f32, BAR),
                        ));
                    }
                    ui.label(RichText::new("Nova").size(18.).strong());
                    ui.add_space(9.);
                    ui.separator();
                    ui.add_space(4.);
                    ui.menu_button("File", |ui| {
                        for (title, d) in [
                            ("Projects & scenes...", Dialog::Open),
                            ("New scene", Dialog::New),
                            ("Reset harbor", Dialog::Demo),
                            ("Scripted example", Dialog::Sample),
                            ("Save as...", Dialog::Save),
                            ("Scene history...", Dialog::History),
                            ("Movement keys...", Dialog::Keys),
                            ("Export game...", Dialog::Export),
                            ("Controls", Dialog::Help),
                        ] {
                            if ui.button(title).clicked() {
                                self.dialog = d;
                                ui.close_menu();
                            }
                        }
                        ui.separator();
                        if ui.button("Show exports folder").clicked() {
                            self.show_folder(package::exports_folder());
                            ui.close_menu();
                        }
                    });
                    ui.label(
                        RichText::new(if self.dirty {
                            format!("{} *", self.name.chars().take(18).collect::<String>())
                        } else {
                            self.name.chars().take(21).collect::<String>()
                        })
                        .color(MUTED),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add_sized([87., 30.], Button::new("Export game"))
                            .clicked()
                        {
                            self.dialog = Dialog::Export
                        }
                        if ui.add_sized([55., 30.], Button::new("Save")).clicked() {
                            self.dialog = Dialog::Save
                        }
                        ui.add_space(4.);
                        if ui
                            .add_enabled(
                                !self.redo.is_empty(),
                                Button::new(if self.ws.tab == Tab::Code {
                                    "Redo scene"
                                } else {
                                    "Redo"
                                })
                                .frame(false),
                            )
                            .clicked()
                        {
                            self.undo(true)
                        }
                        if ui
                            .add_enabled(
                                !self.undo.is_empty(),
                                Button::new(if self.ws.tab == Tab::Code {
                                    "Undo scene"
                                } else {
                                    "Undo"
                                })
                                .frame(false),
                            )
                            .clicked()
                        {
                            self.undo(false)
                        }
                    });
                });
                let rect = Rect::from_center_size(ui.max_rect().center(), vec2(92., 30.));
                if ui
                    .put(rect, accent("▶   Play"))
                    .on_hover_text("Play this scene  ·  F5")
                    .clicked()
                {
                    self.play();
                }
            });
    }
    pub fn add_menu(&mut self, ui: &mut Ui, site: Option<placement::Site>) {
        let parent = self
            .scene
            .get(self.selected)
            .map_or("Scene root", |n| n.name.as_str());
        ui.small(format!(
            "Under   {}",
            parent.chars().take(24).collect::<String>()
        ));
        ui.separator();
        if ui.button("Terrain...").clicked() {
            self.ws.terrain_site = site;
            self.dialog = Dialog::Generate;
            ui.close_menu();
        }
        let mut selected = None;
        ui.menu_button("Effects", |ui| {
            for &k in effects::KINDS {
                if ui.button(k).clicked() {
                    selected = Some(k);
                    ui.close_menu();
                }
            }
        });
        for &k in scene_lab::KINDS {
            if ui.button(k).clicked() {
                selected = Some(k);
                ui.close_menu();
            }
        }
        if let Some(k) = selected {
            self.add(k, site.unwrap_or_else(|| self.center_site()));
        }
    }
    pub fn hierarchy(&mut self, ctx: &Context) {
        SidePanel::left("hierarchy")
            .resizable(true)
            .default_width(212.)
            .width_range(173.0..=315.)
            .frame(panel())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Hierarchy").strong().size(15.));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.menu_button("+ Add", |ui| self.add_menu(ui, None));
                    });
                });
                ui.add_space(3.);
                ui.add(
                    TextEdit::singleline(&mut self.search)
                        .hint_text("Find a node...")
                        .desired_width(f32::INFINITY)
                        .margin(Margin::symmetric(9, 6)),
                );
                ui.add_space(2.);
                let mut dropped = None;
                let root = ui.add_sized(
                    [ui.available_width(), 23.],
                    Button::new(RichText::new("Scene root").color(MUTED))
                        .selected(self.selected == 0),
                );
                if root.clicked() {
                    self.select(0);
                }
                if root.dnd_hover_payload::<Branch>().is_some() {
                    ui.painter().rect_stroke(
                        root.rect,
                        4.,
                        Stroke::new(1.5_f32, MINT),
                        StrokeKind::Inside,
                    );
                }
                if let Some(src) = root.dnd_release_payload::<Branch>() {
                    dropped = Some((src.0, 0));
                }
                let needle = self.search.to_lowercase();
                let mut click = None;
                let mut focus = false;
                let parents = self
                    .scene
                    .iter()
                    .map(|(_, n)| n.parent)
                    .collect::<HashSet<_>>();
                let mut hidden = usize::MAX;
                ui.spacing_mut().item_spacing.y = 1.;
                ScrollArea::both().auto_shrink([false; 2]).show(ui, |ui| {
                    // Keep targets beyond the visible tree accessible during a drag.
                    if DragAndDrop::payload::<Branch>(ctx).is_some() {
                        if let Some(pt) = ctx
                            .pointer_hover_pos()
                            .filter(|p| ui.clip_rect().contains(*p))
                        {
                            let edge = ui.clip_rect();
                            let direction = if pt.y < edge.top() + 16. {
                                1.
                            } else if pt.y > edge.bottom() - 16. {
                                -1.
                            } else {
                                0.
                            };
                            if direction != 0. {
                                ui.scroll_with_delta(vec2(
                                    0.,
                                    direction * ctx.input(|i| i.stable_dt.min(0.05)) * 360.,
                                ));
                                ctx.request_repaint();
                            }
                        }
                    }
                    for (id, depth, _) in self.rt.rows() {
                        if needle.is_empty() {
                            if depth > hidden {
                                continue;
                            }
                            hidden = usize::MAX;
                            if !self.open.contains(&id) && parents.contains(&id) {
                                hidden = depth;
                            }
                        } else {
                            let n = self.scene.get(id).unwrap();
                            if !n.name.to_lowercase().contains(&needle)
                                && !n.kind.to_lowercase().contains(&needle)
                            {
                                continue;
                            }
                        }
                        let depth = if needle.is_empty() { depth } else { 0 };
                        let (r, resp) = ui.allocate_exact_size(
                            vec2(
                                ui.available_width().max(152. + depth.min(20) as f32 * 12.),
                                27.,
                            ),
                            Sense::click_and_drag(),
                        );
                        resp.dnd_set_drag_payload(Branch(id));
                        let chosen = id == self.selected;
                        if chosen && self.scroll_to {
                            resp.scroll_to_me(Some(Align::Center));
                            self.scroll_to = false;
                        }
                        if !ui.is_rect_visible(r) {
                            continue;
                        }
                        let n = self.scene.get(id).unwrap();
                        let p = ui.painter();
                        if chosen || resp.hovered() {
                            p.rect_filled(
                                r,
                                4.,
                                if chosen {
                                    Color32::from_rgb(34, 70, 75)
                                } else {
                                    BLOCK
                                },
                            );
                        }
                        let pt = pos2(r.left() + 9. + depth.min(20) as f32 * 12., r.center().y);
                        let has = parents.contains(&id) && needle.is_empty();
                        if has {
                            let shape = if self.open.contains(&id) {
                                vec![pt + vec2(-3., -2.), pt + vec2(0., 1.), pt + vec2(3., -2.)]
                            } else {
                                vec![pt + vec2(-2., -3.), pt + vec2(1., 0.), pt + vec2(-2., 3.)]
                            };
                            p.add(Shape::line(shape, Stroke::new(1.5_f32, MUTED)));
                        }
                        let c = match n.kind.as_str() {
                            "Group" => Color32::from_rgb(132, 170, 212),
                            "Pickup" => GOLD,
                            "Goal" => CORAL,
                            "Spawn" => MINT,
                            _ => Color32::from_rgb(138, 157, 183),
                        };
                        icon(p, pt + vec2(17., 0.), c, &n.kind);
                        p.text(
                            pt + vec2(32., 0.),
                            Align2::LEFT_CENTER,
                            &n.name,
                            FontId::proportional(13.3),
                            if chosen { MINT } else { TEXT },
                        );
                        if let Some(src) = resp.dnd_hover_payload::<Branch>() {
                            let ok = can_parent(&self.scene, src.0, id);
                            p.rect_stroke(
                                r,
                                4.,
                                Stroke::new(1.5_f32, if ok { MINT } else { CORAL }),
                                StrokeKind::Inside,
                            );
                            if !ok {
                                ctx.set_cursor_icon(CursorIcon::NotAllowed);
                            }
                        }
                        if let Some(src) = resp.dnd_release_payload::<Branch>() {
                            dropped = Some((src.0, id));
                        }
                        if resp.clicked() {
                            if has
                                && resp
                                    .interact_pointer_pos()
                                    .is_some_and(|v| v.x < pt.x + 10.)
                            {
                                if !self.open.remove(&id) {
                                    self.open.insert(id);
                                }
                            } else {
                                click = Some(id);
                                focus = resp.double_clicked()
                            }
                        }
                    }
                });
                if let Some((id, target)) = dropped {
                    self.move_branch(id, target);
                }
                if let Some(id) = click {
                    self.selected = id;
                    if focus {
                        self.focus()
                    }
                }
            });
    }
    pub fn inspector(&mut self, ctx: &Context) {
        SidePanel::right("inspector")
            .resizable(true)
            .default_width(238.)
            .width_range(222.0..=370.)
            .frame(panel())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Inspector").size(15.).strong());
                    if self.selected != 0 {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("#{}", self.selected))
                                    .monospace()
                                    .small()
                                    .color(MUTED),
                            );
                        });
                    }
                });
                ui.add_space(4.);
                let id = self.selected;
                let Ok(mut n) = self.scene.get(id).cloned() else {
                    ui.label("Select an object in the viewport or hierarchy to edit it.");
                    return;
                };
                if n.kind == "Environment" {
                    self.lighting(ui);
                    ui.separator();
                    if ui.button("Reset lighting").clicked() {
                        self.delete()
                    }
                    return;
                }
                ScrollArea::vertical()
                    .auto_shrink([false; 2])
                    .show(ui, |ui| {
                        ui.add(
                            TextEdit::singleline(&mut n.name)
                                .margin(Margin::same(7))
                                .desired_width(f32::INFINITY),
                        );
                        let width = ui.available_width();
                        ui.horizontal(|ui| {
                            ui.label("Type");
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ComboBox::from_id_salt("kind")
                                    .width(width - 66.)
                                    .selected_text(&n.kind)
                                    .show_ui(ui, |ui| {
                                        if n.mesh.is_some() {
                                            ui.selectable_value(&mut n.kind, "Mesh".into(), "Mesh");
                                        }
                                        if n.mesh.is_some() {
                                            ui.selectable_value(
                                                &mut n.kind,
                                                "Terrain".into(),
                                                "Terrain",
                                            );
                                        }
                                        for &k in
                                            scene_lab::KINDS.iter().chain(effects::KINDS.iter())
                                        {
                                            ui.selectable_value(&mut n.kind, k.to_string(), k);
                                        }
                                    });
                            });
                        });
                        let old_parent = n.parent;
                        let parent_name = self
                            .scene
                            .get(n.parent)
                            .map(|n| n.name.as_str())
                            .unwrap_or("Scene root");
                        ui.horizontal(|ui| {
                            ui.label("Parent");
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ComboBox::from_id_salt("parent")
                                    .width(width - 66.)
                                    .truncate()
                                    .selected_text(parent_name)
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(&mut n.parent, 0, "Scene root");
                                        for (k, node) in self.scene.iter() {
                                            if k != id {
                                                ui.selectable_value(
                                                    &mut n.parent,
                                                    k,
                                                    format!("{}  #{}", node.name, k),
                                                );
                                            }
                                        }
                                    });
                            });
                        });
                        ui.add_space(3.);
                        ui.separator();
                        label(ui, "TRANSFORM");
                        vector(ui, "Position", &mut n.position, 0.04, false);
                        vector(ui, "Rotation  (°)", &mut n.rotation, 0.5, false);
                        vector(ui, "Scale", &mut n.scale, 0.02, true);
                        ui.add_space(4.);
                        ui.separator();
                        label(ui, "PROPERTIES");
                        if let Some(h) = effects::hint(&n.kind) {
                            ui.label(RichText::new(h).small().color(MUTED));
                        }
                        if n.kind != "Group" {
                            ui.horizontal(|ui| {
                                ui.label("Color");
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let mut c = n.color.map(|x| (x * 255.).round() as u8);
                                    if ui.color_edit_button_srgb(&mut c).changed() {
                                        n.color = c.map(|x| x as f32 / 255.)
                                    }
                                    ui.label(
                                        RichText::new(format!(
                                            "#{:02X}{:02X}{:02X}",
                                            c[0], c[1], c[2]
                                        ))
                                        .color(MUTED)
                                        .monospace(),
                                    );
                                });
                            });
                        }
                        if n.kind == "PointLight" {
                            ui.label("Scale X sets light range (5 m per unit).");
                        } else if !matches!(n.kind.as_str(), "Group" | "Water") {
                            ui.add(
                                Slider::new(&mut n.roughness, 0.0..=1.0)
                                    .text("Roughness")
                                    .fixed_decimals(2),
                            );
                            ui.add(
                                Slider::new(&mut n.metallic, 0.0..=1.0)
                                    .text("Metallic")
                                    .fixed_decimals(2),
                            );
                        }
                        if n.texture.is_some() {
                            ui.horizontal(|ui| {
                                ui.label("Texture");
                                if ui.small_button("Clear map").clicked() {
                                    n.texture = None;
                                    n.tiling = 1.;
                                }
                            });
                            ui.add(
                                Slider::new(&mut n.tiling, 0.05..=100.)
                                    .logarithmic(true)
                                    .text("Tiles"),
                            );
                        } else if !matches!(n.kind.as_str(), "Group" | "PointLight" | "Water") {
                            ui.label(
                                RichText::new("Drop an image to texture")
                                    .small()
                                    .color(MUTED),
                            );
                        }
                        if n.kind == "RigidBody" {
                            ui.colored_label(MINT, "Dynamic box collider");
                        } else {
                            ui.checkbox(&mut n.solid, "Solid collider");
                        }
                        vector(ui, "Velocity  (units/s)", &mut n.velocity, 0.05, false);
                        if &n != self.scene.get(id).unwrap() {
                            self.record();
                            if n.parent != old_parent {
                                if let Err(e) = self.scene.reparent(id, n.parent) {
                                    n.parent = old_parent;
                                    self.status = e;
                                }
                            }
                            *self.scene.get_mut(id).unwrap() = n;
                            self.rebake();
                        }
                        ui.add_space(4.);
                        ui.separator();
                        ui.horizontal_wrapped(|ui| {
                            if ui.button("Focus").on_hover_text("F").clicked() {
                                self.focus()
                            }
                            if ui.button("Duplicate").on_hover_text("Ctrl+D").clicked() {
                                self.duplicate()
                            }
                            if ui
                                .add(Button::new(RichText::new("Delete").color(CORAL)))
                                .clicked()
                            {
                                self.delete()
                            }
                        });
                        if ui.button("Save as prefab").clicked() {
                            self.dialog = Dialog::Prefab;
                        }
                    });
            });
    }
}
fn vector(ui: &mut Ui, name: &str, v: &mut [f32; 3], rate: f64, positive: bool) {
    ui.label(RichText::new(name).size(12.).color(MUTED));
    let w = (ui.available_width() - 8.) / 3.;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.;
        for i in 0..3 {
            let prefix = ["X ", "Y ", "Z "][i];
            let mut dv = DragValue::new(&mut v[i])
                .prefix(prefix)
                .speed(rate)
                .fixed_decimals(2);
            if positive {
                dv = dv.range(0.001..=10000.);
            }
            let r = ui.add_sized([w, 25.], dv);
            let l = r.rect.left_bottom();
            ui.painter().line_segment(
                [l + vec2(3., -1.), l + vec2(w - 3., -1.)],
                Stroke::new(1.3_f32, camera::AXES[i]),
            );
        }
    });
}
