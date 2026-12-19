use super::*;
use eframe::egui::text::LayoutJob;

pub(super) fn highlight(s: &str) -> LayoutJob {
    let mut job = LayoutJob::default();
    let mut tail = s;
    while !tail.is_empty() {
        let ch = tail.chars().next().unwrap();
        let (len, color) = if tail.starts_with("//") {
            (
                tail.find('\n').unwrap_or(tail.len()),
                Color32::from_rgb(119, 147, 160),
            )
        } else if ch == '"' || ch == '\'' || ch == '`' {
            let mut escape = false;
            let mut len = 1;
            for c in tail[1..].chars() {
                if c == '\n' {
                    break;
                }
                len += c.len_utf8();
                if c == ch && !escape {
                    break;
                }
                escape = c == '\\' && !escape;
            }
            (len, GOLD)
        } else if ch.is_alphanumeric() || ch == '_' {
            let len = tail
                .find(|c: char| !c.is_alphanumeric() && c != '_')
                .unwrap_or(tail.len());
            let color = match &tail[..len] {
                "fn" | "if" | "else" | "true" | "false" | "let" | "const" | "loop" | "while"
                | "return" | "for" | "in" => Color32::from_rgb(222, 153, 255),
                _ if ch.is_ascii_digit() => CORAL,
                _ if tail[len..].starts_with('(') => MINT,
                _ => Color32::from_rgb(200, 221, 255),
            };
            (len, color)
        } else {
            (ch.len_utf8(), Color32::from_rgb(175, 188, 211))
        };
        job.append(
            &tail[..len],
            0.,
            TextFormat {
                font_id: FontId::monospace(14.),
                color,
                ..Default::default()
            },
        );
        tail = &tail[len..];
    }
    job
}
impl Workspace {
    pub fn report(&mut self, error: bool, text: String) {
        if self.console.len() >= 100 {
            self.console.remove(0);
        }
        self.console.push((error, text));
    }
}
impl App {
    pub fn output(&mut self, ctx: &Context) {
        TopBottomPanel::bottom("script-output")
            .resizable(true)
            .default_height(138.)
            .height_range(86.0..=(ctx.available_rect().height() * 0.45).max(86.))
            .frame(
                Frame::new()
                    .fill(PANEL)
                    .inner_margin(Margin::symmetric(14, 8)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.strong("Output");
                    ui.colored_label(
                        MUTED,
                        format!(
                            "{} {}",
                            self.ws.console.len(),
                            if self.ws.console.len() == 1 {
                                "event"
                            } else {
                                "events"
                            }
                        ),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("Clear").clicked() {
                            self.ws.console.clear();
                        }
                    });
                });
                ui.separator();
                ScrollArea::vertical()
                    .stick_to_bottom(true)
                    .auto_shrink([false; 2])
                    .show(ui, |ui| {
                        if self.ws.console.is_empty() {
                            ui.colored_label(
                                MUTED,
                                "Check the script or press F5 to see results and errors here.",
                            );
                        }
                        for (error, line) in &self.ws.console {
                            let (tag, color) = if *error {
                                ("ERROR", CORAL)
                            } else {
                                ("OK", MINT)
                            };
                            ui.horizontal_top(|ui| {
                                ui.colored_label(color, RichText::new(tag).monospace());
                                ui.add(
                                    Label::new(RichText::new(line).monospace().size(12.5))
                                        .selectable(true)
                                        .wrap(),
                                );
                            });
                        }
                    });
            });
    }
    pub fn code(&mut self, ui: &mut Ui) {
        let live = self.game.is_some();
        Frame::new().fill(BAR).inner_margin(14).show(ui,|ui|{
 ui.set_min_size(ui.available_size());
 ui.horizontal_wrapped(|ui|{
 ui.label(RichText::new(format!("{}.rhai",self.name)).strong().size(15.));
 if live{
 if ui.add(accent("Apply and resume")).clicked(){self.reload_live();}
 if ui.button("Keep running old code").clicked(){self.ws.problem.clear();self.ws.live=false;self.paused=false;}
 if ui.button("Stop").clicked(){self.game=None;self.program=None;self.ws.live=false;self.ws.tab=Tab::Code;}
 }else{
 if ui.checkbox(&mut self.ws.scripted,"Use script").changed(){self.dirty=true;}
 if ui.add_enabled(self.ws.original.is_some(),Button::new("Reload file")).clicked(){self.dialog=Dialog::Reload;}
 }
 if ui.button("Check").clicked(){
 self.ws.problem.clear();
 let outcome=script::check(&self.ws.source,&self.scene);
 match outcome{
 Ok(())=>self.ws.report(false,"Check   /   Startup and first update passed.".into()),
 Err(e)=>{self.ws.report(true,format!("Check   /   {e}"));self.ws.problem=e;}
 }
 }
 if !live && self.selected!=0 {
 let marker=format!("// @node {}",self.selected);
 let linked=self.ws.source.lines().any(|l|l.trim()==marker);
 if ui.button(if linked{"Find behavior"}else{"Attach selected"}).on_hover_text("Add or locate a script block for the selected node").clicked(){
 if !linked{
 self.ws.source.push_str(&format!("\n{marker}\nfn on_enter() {{\n    message(\"Player entered\");\n}}\n\nfn update() {{\n    // rotate(\"@self\", 0, 45 * dt(), 0);\n}}\n"));
 self.dirty=true;self.ws.scripted=true;
 }
 self.ws.jump_to=Some(marker);
 }
 }
 if live && ui.button("Inspect variables").clicked(){
 if let Some(program)=&self.program {
 let values=program.inspect();
 self.ws.report(false,if values.is_empty(){"No global variables".into()}else{values.join("\n")});
 }
 }
 ui.toggle_value(&mut self.ws.guide,"API reference");
 if !live{
 if ui.add_enabled(self.ws.scripted,accent("Debug")).on_hover_text("Click a line number to set a breakpoint. With none set, pause at the first statement.").clicked(){self.start_play(true);}
 if !self.ws.breakpoints.is_empty() && ui.button(format!("Clear stops ({})",self.ws.breakpoints.len())).clicked(){self.ws.breakpoints.clear();}
 }
 });
 if !self.ws.scripted{ui.colored_label(GOLD,"Classic rules are active. Enable Use script to run this code in Play and exported games.");}
 ui.separator();
 let w=ui.available_width();
 if self.ws.guide{
 SidePanel::right("api").resizable(true).default_width(312.).width_range(210.0..=(w*0.55).max(210.)).frame(Frame::new().fill(PANEL).inner_margin(12)).show_inside(ui,|ui|{
 ScrollArea::vertical().id_salt("script help").show(ui,|ui|{ui.add(Label::new(RichText::new(script::HELP).monospace().size(12.5)).selectable(true).wrap());});
 });
 }
 let font=FontId::monospace(14.);
 let line_height=ui.fonts(|f|f.row_height(&font));
 let width=ui.available_width().max(250.);
 let height=ui.available_height().max(90.);
 let lines=self.ws.source.bytes().filter(|&c|c==b'\n').count()+1;
 let id=("source",self.ws.revision);
 ScrollArea::both().id_salt(id).auto_shrink([false;2]).show(ui,|ui|{
 ui.horizontal_top(|ui|{
 let margin=48.;
 let (gutter,response)=ui.allocate_exact_size(vec2(margin,(line_height*lines as f32).max(height)),Sense::click());
 if response.clicked(){if let Some(pos)=response.interact_pointer_pos(){let n=((pos.y-gutter.top())/line_height) as usize+1;if n<=lines && !self.ws.breakpoints.insert(n){self.ws.breakpoints.remove(&n);}}}
 response.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Toggle breakpoint");
 let p=ui.painter();let visible=ui.clip_rect();
 let start=((visible.top()-gutter.top())/line_height).max(0.) as usize;
 let end=(((visible.bottom()-gutter.top())/line_height+2.) as usize).min(lines);
 for n in start..end{if self.ws.breakpoints.contains(&(n+1)){p.circle_filled(gutter.left_top()+vec2(5.,line_height*(n as f32+0.5)),4.,CORAL);}p.text(gutter.right_top()+vec2(-10.,line_height*n as f32),Align2::RIGHT_TOP,n+1,font.clone(),MUTED);}
 let mut layouter=|ui:&Ui,text:&str,_:f32|{let job=highlight(text);ui.fonts(|f|f.layout_job(job))};
 let mut response=TextEdit::multiline(&mut self.ws.source).code_editor().font(font).id_salt(id).lock_focus(true)
 .desired_width((width-margin-20.).max(200.)).desired_rows((height/line_height)as usize)
 .char_limit(256*1024).margin(0.).frame(false).layouter(&mut layouter).show(ui);
 if let Some(marker)=self.ws.jump_to.take(){
 if let Some(at)=self.ws.source.split_inclusive('\n').scan(0usize,|idx,line|{let i=*idx;*idx+=line.len();Some((i,line))}).find_map(|(i,l)|(l.trim()==marker).then_some(i)){
 let char_at=self.ws.source[..at].chars().count();
 let row=self.ws.source[..at].lines().count();
 let y=gutter.top()+row as f32*line_height;
 ui.scroll_to_rect(Rect::from_min_size(pos2(gutter.right(),y),vec2(5.,line_height)),Some(Align::Center));
 response.state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(char_at))));
 response.state.store(ui.ctx(),response.response.id);response.response.request_focus();
 }
 }else if response.response.has_focus(){
 if let Some(range)=response.cursor_range.filter(|r|r.is_empty()){
 let cursor=range.primary.ccursor.index;
 let prefix:String=self.ws.source.chars().take(cursor).collect();
 let word=prefix.rsplit(|c:char|!c.is_alphanumeric()&&c!='_').next().unwrap_or("");
 if word.len()>=2 {
 let completions=["position","translate","rotation","rotate","scale","velocity","color","touching","near","distance","teleport","target","clear_target","message","sound","counter","win","time","grounded","pressed","key","player_x","player_y","player_z","world_x","world_y","world_z","exists","add_score","set_score","score","create_object","destroy","on_enter","on_exit","on_interact","on_start","update"];
 let options=completions.iter().filter(|s|s.starts_with(word)&&s.len()>word.len()).take(4).copied().collect::<Vec<_>>();
 if !options.is_empty(){
 let tip=response.galley.pos_from_cursor(&range.primary).translate(response.galley_pos.to_vec2());
 if ui.clip_rect().intersects(tip){
 let next=Area::new(egui::Id::new("api suggestions")).order(Order::Foreground).fixed_pos(tip.left_bottom()).show(ui.ctx(),|ui|{
 Frame::popup(ui.style()).show(ui,|ui|{
 for opt in options{if ui.selectable_label(false,RichText::new(opt).monospace().color(MINT)).clicked(){return Some(opt);}}
 None
 }).inner
 }).inner;
 if let Some(opt)=next{
 let suffix=&opt[word.len()..];self.ws.source.insert_str(prefix.len(),suffix);
 response.state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(cursor+suffix.len()))));
 response.state.store(ui.ctx(),response.response.id);response.response.request_focus();self.dirty=true;
 }
 }
 }
 }
 }
 }
 if response.response.changed(){if self.ws.source.bytes().filter(|&c|c==b'\n').count()+1!=lines{self.ws.breakpoints.clear();} self.dirty=true;self.ws.problem.clear();}
 });
 });
 });
    }
    fn reload_live(&mut self) {
        if let Some(g) = &mut self.game {
            match script::reload(&self.ws.source, g) {
                Err(e) => {
                    self.ws.report(true, format!("Apply   /   {e}"));
                    self.ws.problem = e;
                }
                Ok((next, script)) => {
                    self.ws
                        .report(false, "Applied script and resumed play.".into());
                    *g = next;
                    self.program = Some(script);
                    self.ws.pending.clear();
                    self.ws.live = false;
                    self.ws.problem.clear();
                    self.paused = false;
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn highlight_preserves_utf8() {
        let s = "fn update() { // résumé\n  message(\"Café ⚡\");\n}\n";
        assert_eq!(highlight(s).text, s);
    }
}
