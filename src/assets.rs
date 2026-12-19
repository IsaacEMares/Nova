use super::*;
use ::image::{imageops::FilterType, ImageReader, Limits};
use std::{collections::HashMap, path::Path, sync::Arc};
#[derive(Default)]
pub struct Browser {
    files: Option<Vec<String>>,
    previews: HashMap<String, TextureHandle>,
    filter: String,
    prefabs: Option<Vec<String>>,
}
fn load_image(path: &Path) -> Result<Arc<[u8]>, String> {
    let bytes = package::read_bounded(path, 16 * 1024 * 1024).map_err(|e| e.to_string())?;
    let mut reader = ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let im = reader
        .decode()
        .map_err(|e| e.to_string())?
        .resize_exact(256, 256, FilterType::Triangle)
        .to_rgba8();
    Ok(im.into_raw().into())
}
fn model(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("glb"))
}
#[derive(Clone)]
pub enum Asset {
    BuiltIn(usize),
    File(String),
    Prefab(String),
}
const PRESETS: [&str; 4] = ["Glacier tile", "Timber", "Brick", "Checker"];
impl Asset {
    pub fn label(&self) -> &str {
        match self {
            Self::BuiltIn(i) => PRESETS[*i],
            Self::File(n) | Self::Prefab(n) => n,
        }
    }
    pub fn texture(&self) -> bool {
        match self {
            Self::BuiltIn(_) => true,
            Self::File(n) => !model(Path::new(n)),
            _ => false,
        }
    }
}
pub fn paintable(n: &Node) -> bool {
    !matches!(
        n.kind.as_str(),
        "Group" | "PointLight" | "Water" | "Environment"
    ) && !effects::KINDS.contains(&n.kind.as_str())
}
impl App {
    fn paint_texture(&mut self, id: Id, mut bytes: Arc<[u8]>) -> Result<(), String> {
        let n = self.scene.get(id).map_err(|_| "Select a mesh first")?;
        if !paintable(n) {
            return Err("Select a mesh before applying the texture".into());
        }
        if let Some(used) = self
            .scene
            .iter()
            .filter_map(|(_, n)| n.texture.as_ref())
            .find(|b| b.as_ref() == bytes.as_ref())
        {
            bytes = used.clone()
        }
        let mut unique = self
            .scene
            .iter()
            .filter(|(i, _)| *i != id)
            .filter_map(|(_, n)| n.texture.as_ref().map(|v| v.as_ptr()))
            .collect::<HashSet<_>>();
        unique.insert(bytes.as_ptr());
        if unique.len() > 24 {
            return Err("Clear a map first. Each level supports up to 24 different images.".into());
        }
        self.record();
        let n = self.scene.get_mut(id)?;
        n.texture = Some(bytes);
        n.color = [1.; 3];
        self.status = format!("Texture applied to {}", n.name);
        self.select(id);
        Ok(())
    }
    pub fn apply_asset(
        &mut self,
        item: &Asset,
        site: Option<placement::Site>,
    ) -> Result<(), String> {
        let target = site.map_or(self.selected, |p| p.hit);
        match item {
            Asset::BuiltIn(i) => self.paint_texture(target, templates::surface(*i)),
            Asset::File(file) => {
                let path = project::asset_path(&self.ws.project, file)?;
                if model(&path) {
                    self.drop_glb(&path, site.unwrap_or_else(|| self.center_site()))
                } else {
                    self.paint_texture(target, load_image(&path)?)
                }
            }
            Asset::Prefab(name) => {
                let mut draft = self.scene.clone();
                let (id, extra) = prefab::instantiate(&self.ws.project, &mut draft, name, [0.; 3])?;
                let code = behavior::merge(&self.ws.source, &extra)?;
                self.insert_at(draft, id, site.unwrap_or_else(|| self.center_site()), true)?;
                self.ws.set_code(code);
                if !extra.is_empty() && !self.ws.scripted {
                    self.status = "Prefab added. Enable Use script to run its behavior.".into();
                }
                Ok(())
            }
        }
    }
    pub fn drop_asset(&mut self, path: &Path, pt: Option<Pos2>) -> Result<(), String> {
        let stored = project::add_asset(&self.ws.project, path)?;
        self.ws.browser.files = None;
        let site = self.ws.viewport.and_then(|r| {
            pt.filter(|p| r.contains(*p))
                .map(|p| placement::pointer(&self.scene, &self.rt, &self.cam, r, p, true))
        });
        if self.ws.tab == Tab::Code || (self.ws.tab == Tab::Assets && site.is_none()) {
            self.status = "Copied to project assets".into();
            return Ok(());
        }
        if model(&stored) {
            self.drop_glb(&stored, site.unwrap_or_else(|| self.center_site()))
        } else {
            self.paint_texture(site.map_or(self.selected, |p| p.hit), load_image(&stored)?)
        }
    }

    pub fn assets(&mut self, ctx: &Context) {
        TopBottomPanel::bottom("assets shelf").resizable(true).default_height(205.)
        .height_range(144.0..=(ctx.available_rect().height()*0.55).max(150.))
        .frame(Frame::new().fill(PANEL).inner_margin(Margin::symmetric(12,8)))
        .show(ctx,|ui|{
            ui.horizontal_wrapped(|ui|{
                ui.strong("Assets");
                ui.add(TextEdit::singleline(&mut self.ws.browser.filter).hint_text("Find an asset...").desired_width(125.).margin(5.));
                if ui.button("Refresh").clicked(){self.ws.browser=Default::default();}
                if ui.button("Folder").clicked(){self.reveal(&self.ws.project.clone());}
                if ui.button("+ Save prefab").clicked(){self.dialog=Dialog::Prefab;}
            });
            ui.colored_label(MUTED,"Drag onto the scene or click to use. Drop GLB, PNG or JPG files here to import.");
            let b=&mut self.ws.browser;
            let files=b.files.get_or_insert_with(||project::assets(&self.ws.project));
            let prefabs=b.prefabs.get_or_insert_with(||prefab::list(&self.ws.project));
            let query=b.filter.to_lowercase();
            let mut chosen=None;
            let items=files.iter().cloned().map(Asset::File)
                .chain(prefabs.iter().cloned().map(Asset::Prefab))
                .chain((0..4).map(Asset::BuiltIn));
            ScrollArea::vertical().auto_shrink([false;2]).show(ui,|ui|{
              ui.horizontal_wrapped(|ui|{
               for item in items {
                let name=item.label();
                if !query.is_empty()&&!name.to_lowercase().contains(&query){continue;}
                let (r,res)=ui.allocate_exact_size(vec2(112.,103.),Sense::click_and_drag());
                if !ui.is_rect_visible(r){continue;}
                res.dnd_set_drag_payload(item.clone());
                let p=ui.painter();
                p.rect_filled(r,6.,if res.hovered()||res.dragged(){BLOCK}else{BAR});
                let art=Rect::from_min_size(r.min+vec2(6.,6.),vec2(100.,68.));
                if item.texture(){
                    let key=format!("{}-{name}",matches!(item,Asset::BuiltIn(_)));
                    let thumb=b.previews.entry(key.clone()).or_insert_with(||{
                        let data=match &item {
                            Asset::BuiltIn(i)=>Ok(templates::surface(*i)),
                            _=>project::asset_path(&self.ws.project,name).and_then(|p|load_image(&p))
                        };
                        let img=match data {Ok(bytes)=>ColorImage::from_rgba_unmultiplied([256,256],&bytes),Err(_)=>ColorImage::new([1,1],CORAL)};
                        ui.ctx().load_texture(&key,img,TextureOptions::LINEAR)
                    });
                    p.image(thumb.id(),art,Rect::from_min_max(Pos2::ZERO,pos2(1.,1.)),Color32::WHITE);
                }else{
                    let prefab=matches!(item,Asset::Prefab(_));
                    p.rect_filled(art,4.,if prefab{Color32::from_rgb(57,51,85)}else{Color32::from_rgb(28,58,68)});
                    p.text(art.center(),Align2::CENTER_CENTER,if prefab{"PREFAB"}else{"3D   /   GLB"},FontId::monospace(13.),if prefab{Color32::from_rgb(199,177,255)}else{MINT});
                }
                let label=if name.chars().count()>14{format!("{}…",name.chars().take(12).collect::<String>())}else{name.to_owned()};
                p.text(r.center_bottom()-vec2(0.,15.),Align2::CENTER_CENTER,label,FontId::proportional(12.),Color32::WHITE);
                if res.on_hover_text(name).clicked(){chosen=Some(item);}
               }
              });
            });
            if let Some(item)=chosen {
                if let Err(e)=self.apply_asset(&item,None){self.status=e;}
            }
        });
    }
}
