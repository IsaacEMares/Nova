use super::*;
#[derive(PartialEq, Copy, Clone, Default)]
pub enum Tab {
    #[default]
    Scene,
    Code,
    Assets,
}
#[derive(Default)]
pub struct Workspace {
    pub project: String,
    pub draft: String,
    pub source: String,
    pub scripted: bool,
    pub tab: Tab,
    pub live: bool,
    pub problem: String,
    pub revision: u64,
    pub browser: assets::Browser,
    pub libraries: Vec<String>,
    pub levels: Vec<String>,
    pub original: Option<String>,
    pub last_saved: Option<String>,
    pub console: Vec<(bool, String)>,
    pub viewport: Option<Rect>,
    pub context_site: Option<placement::Site>,
    pub terrain_site: Option<placement::Site>,
    pub guide: bool,
    pub jump_to: Option<String>,
    pub breakpoints: HashSet<usize>,
    pub debugger: Option<debug::Session>,
    pub controls: bindings::Bindings,
    pub pending: HashSet<String>,
    pub history: Vec<String>,
    pub tool: usize,
    pub snap: bool,
    pub residual: f32,
    pub guide_grid: bool,
    pub terrain: terrain::Settings,
    pub quality: usize,
}
pub fn display(p: &str) -> &str {
    if p.is_empty() {
        "Local scenes"
    } else {
        p
    }
}
impl App {
    pub fn script_error(&mut self, msg: String) {
        self.ws.debugger = None;
        self.status = "Script stopped".into();
        self.ws.report(true, format!("Play   /   {msg}"));
        self.ws.problem = msg;
        self.program = None;
        self.paused = true;
        if !self.player {
            self.game = None;
            self.ws.tab = Tab::Code;
            self.ws.live = false;
        } else if self.game.is_none() {
            self.game = Some(Game::new_scripted(&self.scene));
        }
    }
    pub fn load_document(
        &mut self,
        project: String,
        name: String,
        scene: Scene,
        code: String,
        scripted: bool,
        saved: bool,
    ) {
        self.replace(scene, name);
        self.ws.project = project;
        self.ws.breakpoints.clear();
        self.ws.source = code;
        self.ws.scripted = scripted;
        self.ws.original = saved.then(|| self.name.clone());
        self.ws.last_saved = saved.then(|| self.ws.source.clone());

        self.ws.problem.clear();
        self.ws.revision += 1;
        self.ws.console.clear();
        self.ws.tab = Tab::Scene;
        self.ws.browser = Default::default();
        if let Some(id) = self
            .scene
            .iter()
            .find(|(_, n)| n.name == "Cube" || n.name == "Crystal 3")
            .map(|(id, _)| id)
        {
            self.selected = id;
        }
        self.dirty = !saved;
    }
    fn project_change(&mut self, name: String) {
        self.ws.levels = project::scenes(&name);
        self.ws.draft = name;
    }
    fn save_project(&mut self) -> Result<(), String> {
        let p = &self.ws.draft;
        project::save(
            p,
            &self.filename,
            &self.scene,
            &self.ws.source,
            self.ws.scripted,
        )?;
        self.ws.project = p.clone();
        self.name = self.filename.clone();
        self.ws.original = Some(self.name.clone());
        self.ws.last_saved = Some(self.ws.source.clone());
        self.ws.browser = Default::default();
        self.status = format!("Saved   /   {}", self.name);
        self.dirty = false;
        self.dialog = Dialog::None;
        Ok(())
    }
    fn export_project(&mut self) -> Result<(), String> {
        let path = package::export_game(
            &self.filename,
            &self.scene,
            &self.ws.source,
            self.ws.scripted,
        )
        .inspect_err(|e| {
            if self.ws.scripted {
                self.ws.report(true, format!("Export   /   {e}"));
            }
        })?;
        self.status = format!(
            "Exports   /   {}",
            path.file_name().unwrap().to_string_lossy()
        );
        self.dialog = Dialog::None;
        Ok(())
    }
    pub fn modal(&mut self, ctx: &Context) {
        let d = self.dialog;
        if d == Dialog::None {
            self.prev_dialog = d;
            return;
        }
        if self.prev_dialog != d {
            self.prev_dialog = d;
            self.error.clear();
            self.filename = self.name.clone();
            self.ws.libraries = project::list();
            self.project_change(self.ws.project.clone());
            if d == Dialog::History {
                self.ws.history = project::backups(&self.ws.project, &self.name);
            }
            if d == Dialog::Prefab {
                self.filename = self
                    .scene
                    .get(self.selected)
                    .map_or("Object".into(), |n| n.name.clone());
            }
            if d == Dialog::NewProject {
                self.ws.draft.clear();
            }
        }
        let modal=Modal::new("project dialog".into()).frame(Frame::window(&ctx.style()).inner_margin(20)).show(ctx,|ui|{
 ui.set_width(if d==Dialog::Open{562.}else{432.});
 ui.heading(match d{Dialog::Generate=>"Generate terrain",Dialog::Prefab=>"Save reusable object",Dialog::Ridge=>"Open Windmill Ridge?",Dialog::History=>"Scene history",Dialog::Keys=>"Movement keys",Dialog::Open=>"Projects and scenes",Dialog::NewProject=>"Create a project",Dialog::Save=>"Save scene",Dialog::Export=>"Export Windows game",Dialog::New=>"Start from a blank scene?",Dialog::Sample=>"Open Sky Relay?",Dialog::Demo=>"Open Beacon Harbor?",Dialog::Physics=>"Open the physics lab?",Dialog::Reload=>"Reload script from disk?",Dialog::Help=>"Controls",_=>"Close Nova?"});
 ui.add_space(5.);
 if self.dirty&&matches!(d,Dialog::Open|Dialog::Demo|Dialog::New|Dialog::Sample|Dialog::Physics|Dialog::Ridge|Dialog::Close){
 ui.colored_label(GOLD,"Continuing will discard your unsaved changes.");
 }
 match d{
 Dialog::Keys=>{self.ws.controls.show(ui);},
 Dialog::Prefab=>{
 ui.label("Save the selection, descendants and attached scripts in the current project's Prefabs folder. Insert copies from Assets.");
 ui.add(TextEdit::singleline(&mut self.filename).desired_width(f32::INFINITY).margin(7.));
 if ui.add(accent("Save prefab")).clicked(){match prefab::save(&self.ws.project,&self.scene,self.selected,&self.filename,&self.ws.source){Err(e)=>self.error=e,Ok(())=>{self.dialog=Dialog::None;self.ws.browser=Default::default();self.status="Prefab saved".into();}}}
 },
 Dialog::Generate=>{
 self.ws.terrain.controls(ui);
 if ui.add(accent("Add to scene")).clicked(){let mut draft=self.scene.clone();
 let site=self.ws.terrain_site.unwrap_or_else(||self.center_site());
 match terrain::generate(&mut draft,&self.ws.terrain).and_then(|id|self.insert_at(draft,id,site,false)){Ok(())=>{self.dialog=Dialog::None;self.ws.tab=Tab::Scene;},Err(e)=>self.error=e}}
 },
 Dialog::History=>{
 ui.label(format!("{}   /   {}",display(&self.ws.project),self.name));
 ui.label("Open an earlier version as a new copy. The current files stay on disk.");
 if self.dirty{ui.colored_label(GOLD,"Opening a revision discards unsaved edits.");}
 if self.ws.history.is_empty(){ui.label("Versions appear when you save over an existing scene.");}
 ScrollArea::vertical().max_height(280.).show(ui,|ui|{for revision in self.ws.history.clone(){
 if ui.button(project::revision_label(&revision)).clicked(){
 match project::revision(&self.ws.project,&self.name,&revision){
 Ok((s,code,active))=>self.load_document(self.ws.project.clone(),format!("{} restored",self.name.chars().take(69).collect::<String>()),s,code,active,false),
 Err(e)=>self.error=e}
 }
 }});
 },
 Dialog::Open=>{
 ui.columns(2,|cols|{
 cols[0].label(RichText::new("PROJECTS").small().color(MUTED));
 cols[1].label(RichText::new("SCENES").small().color(MUTED));
 ScrollArea::vertical().id_salt("projects").max_height(185.).show(&mut cols[0],|ui|{
 for p in std::iter::once(String::new()).chain(self.ws.libraries.clone()){
 if ui.selectable_label(self.ws.draft==p,display(&p)).clicked(){self.project_change(p);}
 }});
 ScrollArea::vertical().id_salt("scenes").max_height(185.).show(&mut cols[1],|ui|{
 if self.ws.levels.is_empty(){ui.label(RichText::new("No saved scenes here yet.").color(MUTED));}
 for name in self.ws.levels.clone(){
 if ui.button(&name).clicked(){
 match project::load(&self.ws.draft,&name){
 Ok((s,code,active))=>self.load_document(self.ws.draft.clone(),name,s,code,active,true),
 Err(e)=>self.error=e}
 }}
 });
 });
 ui.separator();
 ui.horizontal(|ui|{
 if ui.add(accent("+ New project")).clicked(){self.dialog=Dialog::NewProject}
 if ui.button("Use for current scene").clicked(){self.ws.project=self.ws.draft.clone();self.ws.original=None;self.ws.last_saved=None;self.ws.browser=Default::default();self.dirty=true;self.dialog=Dialog::None;}
 if ui.button("Show folder").clicked(){self.reveal(&self.ws.draft.clone());}
 });
 ui.add_space(6.);
 ui.label(RichText::new("TEMPLATES").small().color(MUTED));
 ui.horizontal(|ui|{for (title,dlg)in [("Blank",Dialog::New),("Sky Relay",Dialog::Sample),("Physics lab",Dialog::Physics),("Windmill Ridge",Dialog::Ridge),("Beacon Harbor",Dialog::Demo)]{if ui.button(title).clicked(){self.dialog=dlg}}});
 },
 Dialog::NewProject=>{
 ui.label("Create a separate project with its own scenes, scripts and assets. Your current scene will be saved as the first level.");
 ui.add(TextEdit::singleline(&mut self.ws.draft).hint_text("Project name").desired_width(f32::INFINITY).margin(8.));
 ui.label("First scene");ui.add(TextEdit::singleline(&mut self.filename).desired_width(f32::INFINITY).margin(8.));
 if ui.add(accent("Create and save")).clicked(){
 let result=package::check_name(&self.filename).map_err(|e|e.to_string()).and_then(|_|self.scene.validate()).and_then(|_|project::create(&self.ws.draft).map(|_|())).and_then(|_|self.save_project());
 if let Err(e)=result{self.error=e;}
 }
 },
 Dialog::Save|Dialog::Export=>{
 if d==Dialog::Save{
 ui.label("Project");
 let mut p=self.ws.draft.clone();
 ComboBox::from_id_salt("saveproj").width(ui.available_width()).selected_text(display(&p)).show_ui(ui,|ui|{
 for project in std::iter::once(String::new()).chain(self.ws.libraries.clone()){
 let title=display(&project).to_string();ui.selectable_value(&mut p,project,title);
 }});
 if p!=self.ws.draft{self.project_change(p)}
 if ui.link("+ Create a project").clicked(){self.dialog=Dialog::NewProject;}
 ui.label("Scene name");
 }else{
 ui.label("Build a standalone .exe in Exports beside Nova. It includes geometry, textures and the active gameplay rules.");
 }
 ui.add(TextEdit::singleline(&mut self.filename).desired_width(f32::INFINITY).margin(8.));
 if d==Dialog::Save&&self.ws.levels.iter().any(|s|s.eq_ignore_ascii_case(&self.filename)){
 ui.colored_label(GOLD,"Saving will replace this level and back up its previous files.");
 if let Ok(current)=project::read_script(&self.ws.draft,&self.filename){
 if self.ws.original.as_ref()==Some(&self.filename)&&self.ws.project==self.ws.draft&&self.ws.last_saved.as_ref().is_some_and(|v|*v!=current){ui.colored_label(CORAL,"The script was edited outside Nova. Save under a different name to keep both versions.");}
 }}
 if ui.add(accent(if d==Dialog::Save{"Save scene"}else{"Export game"})).clicked(){
 let res=if d==Dialog::Save{self.save_project()}else{self.export_project()};
 if let Err(e)=res{self.error=e}
 }
 },
 Dialog::Help=>{
 ScrollArea::vertical().max_height(330.).show(ui,|ui|{
 for(l,r)in [("Drop .glb","Import a static model"),("Drop PNG or JPG","Apply to the mesh under the pointer"),("Right click","Add on a surface under the selected parent"),("Drag a node","Reparent onto a node or Scene root"),("Assets","Drag files and prefabs into the 3D view"),("F3","Performance overlay"),("W / E / R","Move, rotate or scale handles"),("Hold Ctrl","Snap changes with a handle"),("Click","Select object"),("Drag / Shift + drag","Orbit / pan the camera"),("Scroll","Zoom"),("Drag an axis","Move in world space"),("F  /  Home","Frame selection / reset camera"),("Ctrl+D  /  Delete","Duplicate / remove subtree"),("Ctrl+Z  /  Ctrl+Y","Undo / redo"),("Ctrl+S  /  Ctrl+O","Save / open"),("F5  /  Esc","Play / stop"),("WASD + Space","Move / jump"),("R  /  P","Restart / pause"),("E","Activate the Sky Relay switch")]{
 ui.horizontal(|ui|{ui.add_sized([134.,20.],Label::new(RichText::new(l).color(MINT)));ui.label(r);});}
 });
 },
 Dialog::Reload=>{
 ui.label("Replace the script in the editor with its saved .rhai file. Unsaved changes to the text will be lost.");
 if ui.add(accent("Reload from disk")).clicked(){
 match project::read_script(&self.ws.project,&self.name){
 Ok(s)=>{self.ws.breakpoints.clear();self.ws.source=s.clone();self.ws.last_saved=Some(s);self.ws.revision+=1;self.ws.problem.clear();self.dialog=Dialog::None;self.status="Reloaded script".into();}
 Err(e)=>self.error=e}
 }
 },
 _=>{
 ui.label(match d{Dialog::Ridge=>"Explore a generated hillside and collect the crystals.",Dialog::Sample=>"A scripted game. Walk up to the orange cube, press E, then reach the gate. Open Script to change the rules.",Dialog::Physics=>"Watch 18 dynamic boxes drop onto the platform. Add a RigidBody in the hierarchy to experiment.",Dialog::New=>"Start with solid ground and a player spawn. Add objects and use Script for your own rules.",Dialog::Demo=>"Collect five crystals and return to the harbor light.",_=>"Close the editor and discard unsaved changes."});
 if ui.add(accent(if d==Dialog::Close{"Discard and close"}else{"Open scene"})).clicked(){match d{
 Dialog::Close=>{self.allow_close=true;self.dirty=false;ctx.send_viewport_cmd(ViewportCommand::Close)},
 Dialog::Ridge=>self.load_document(self.ws.project.clone(),"Windmill Ridge".into(),terrain::sample(),String::new(),false,false),
 Dialog::Demo=>self.load_document(self.ws.project.clone(),"Beacon Harbor".into(),world::harbor(),script::HARBOR.into(),false,false),
 Dialog::Sample|Dialog::Physics=>self.load_document(self.ws.project.clone(),if d==Dialog::Sample{"Sky Relay"}else{"Physics lab"}.into(),templates::relay(d==Dialog::Physics),script::STARTER.into(),true,false),
 _=>self.load_document(self.ws.project.clone(),"Untitled".into(),blank(),"fn on_start() { }\n\nfn update() {\n    // Your game logic runs at 60 Hz.\n}\n".into(),false,false)
 }}
 }};
 if !self.error.is_empty(){ui.colored_label(CORAL,&self.error);}
 ui.add_space(4.);
 if ui.button(if d==Dialog::Help{"Done"}else{"Cancel"}).clicked(){self.dialog=Dialog::None;}
 });
        if modal.should_close() {
            self.dialog = Dialog::None;
        }
    }
    pub fn reveal(&mut self, p: &str) {
        self.show_folder(project::folder(p));
    }
    pub fn show_folder(&mut self, folder: Result<PathBuf, String>) {
        let result = folder.and_then(|dir| {
            std::process::Command::new("explorer.exe")
                .arg(dir)
                .spawn()
                .map(|_| ())
                .map_err(|e| e.to_string())
        });
        if let Err(e) = result {
            self.status = e.clone();
            self.error = e;
        }
    }
    pub fn tabs(&mut self, ctx: &Context) {
        TopBottomPanel::top("workspace tabs")
            .exact_height(38.)
            .frame(
                Frame::new()
                    .fill(PANEL)
                    .inner_margin(Margin::symmetric(12, 0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    if ui.button("Projects").clicked() {
                        self.dialog = Dialog::Open
                    }
                    ui.add_sized(
                        [120., 24.],
                        Label::new(RichText::new(display(&self.ws.project)).color(MUTED))
                            .truncate(),
                    )
                    .on_hover_text(display(&self.ws.project));
                    ui.separator();
                    for (label, t) in [
                        ("3D Scene", Tab::Scene),
                        ("Assets", Tab::Assets),
                        ("Script", Tab::Code),
                    ] {
                        if ui
                            .selectable_label(self.ws.tab == t, RichText::new(label).strong())
                            .clicked()
                        {
                            self.ws.tab = t;
                        }
                    }
                    ui.add_space(6.);
                    ui.menu_button("+ Template", |ui| {
                        for (label, d) in [
                            ("Blank", Dialog::New),
                            ("Sky Relay   /   Scripted", Dialog::Sample),
                            ("Physics lab", Dialog::Physics),
                            ("Windmill Ridge", Dialog::Ridge),
                            ("Beacon Harbor", Dialog::Demo),
                        ] {
                            if ui.button(label).clicked() {
                                self.dialog = d;
                                ui.close_menu()
                            }
                        }
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .button(if self.ws.scripted {
                                "Scripted rules"
                            } else {
                                "Classic rules"
                            })
                            .on_hover_text("Open the gameplay script")
                            .clicked()
                        {
                            self.ws.tab = Tab::Code;
                        }
                        ui.label(RichText::new("NOVA   0.4.2").color(MUTED).small());
                    });
                });
            });
    }
}
