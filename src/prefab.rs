//! Prefabs are self-contained single-root scenes. Instances are ordinary local
//! scene nodes. Editing an instance never changes the source file or its peers.
use crate::{package, project, Id, Scene};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

fn directory(root: &Path, create: bool) -> Result<PathBuf, String> {
    package::child_dir(root, "Prefabs", create).map_err(|e| format!("Prefabs folder: {e}"))
}
fn check(name: &str) -> Result<(), String> {
    package::check_name(name).map_err(|e| format!("Prefab name: {e}"))
}
fn list_at(root: &Path) -> Vec<String> {
    let Ok(entries) =
        directory(root, false).and_then(|p| fs::read_dir(p).map_err(|e| e.to_string()))
    else {
        return vec![];
    };
    let mut result: Vec<_> = entries
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let name = path.file_stem()?.to_str()?;
            if !path.extension()?.eq_ignore_ascii_case("prefab") || check(name).is_err() {
                return None;
            }
            let m = fs::symlink_metadata(path.as_path()).ok()?;
            (m.is_file() && !package::redirected(&m) && m.len() <= MAX_BYTES)
                .then(|| name.to_owned())
        })
        .collect();
    result.sort_by_cached_key(|name| name.to_lowercase());
    result
}
pub fn list(project: &str) -> Vec<String> {
    project::folder(project)
        .map(|p| list_at(&p))
        .unwrap_or_default()
}

// Reuse matching immutable buffers across repeated instances, including after
// decoding a file. Each unique incoming resource is compared only once.
struct Resources<T> {
    candidates: HashMap<usize, Vec<Arc<[T]>>>,
    seen: HashMap<usize, Arc<[T]>>,
}
impl<T: PartialEq> Resources<T> {
    fn new(items: impl Iterator<Item = Arc<[T]>>) -> Self {
        let mut ids = HashSet::new();
        let mut candidates: HashMap<usize, Vec<Arc<[T]>>> = HashMap::new();
        for data in items {
            if ids.insert(data.as_ptr()) {
                candidates.entry(data.len()).or_default().push(data)
            }
        }
        Self {
            candidates,
            seen: HashMap::new(),
        }
    }
    fn share(&mut self, data: &mut Option<Arc<[T]>>) {
        let Some(value) = data else { return };
        let key = value.as_ptr() as usize;
        let chosen = self.seen.entry(key).or_insert_with(|| {
            self.candidates
                .get(&value.len())
                .and_then(|matches| matches.iter().find(|v| v.as_ref() == value.as_ref()))
                .unwrap_or(value)
                .clone()
        });
        *value = chosen.clone();
    }
}

// Traverse in parent-first order. A reparented child can have a lower ID than
// its parent. Only descendants of 'id' are included and IDs are always fresh.
fn copy_branch(
    src: &Scene,
    id: Id,
    dst: &mut Scene,
    world: [f32; 3],
) -> Result<HashMap<Id, Id>, String> {
    src.get(id)?;
    if !world.iter().all(|c| c.is_finite()) {
        return Err("Choose a finite position".into());
    }
    let mut meshes = Resources::new(dst.iter().filter_map(|(_, n)| n.mesh.clone()));
    let mut textures = Resources::new(dst.iter().filter_map(|(_, n)| n.texture.clone()));
    let mut remap = HashMap::new();
    for (key, _) in src.world_matrices()? {
        let original = src.get(key)?;
        let parent = if key == id {
            0
        } else if let Some(&p) = remap.get(&original.parent) {
            p
        } else {
            continue;
        };
        let mut n = original.clone();
        n.parent = parent;
        if key == id {
            n.position = world
        }
        meshes.share(&mut n.mesh);
        textures.share(&mut n.texture);
        let new = dst.insert(parent, &n.name)?;
        *dst.get_mut(new)? = n;
        remap.insert(key, new);
    }
    Ok(remap)
}

const MAGIC: &[u8] = b"NOVA-PREFAB-2\n";
const MAX_BYTES: u64 = package::MAX_SCENE + package::MAX_SCRIPT as u64 + 32;
#[cfg(test)]
fn save_at(root: &Path, scene: &Scene, id: Id, name: &str) -> Result<(), String> {
    save_scripted(root, scene, id, name, "")
}
fn save_scripted(
    root: &Path,
    scene: &Scene,
    id: Id,
    name: &str,
    source: &str,
) -> Result<(), String> {
    check(name)?;
    let mut single = Scene::default();
    let map = copy_branch(scene, id, &mut single, [0.; 3])?;
    let code = crate::behavior::merge("", &crate::behavior::remap(source, &map))?;
    let text = package::encode(&single).map_err(|e| e.to_string())?;
    let path = directory(root, true)?.join(format!("{name}.prefab"));
    let mut file = File::create_new(&path).map_err(|e| match e.kind() {
        ErrorKind::AlreadyExists => "That prefab already exists. Pick another name.".to_owned(),
        _ => format!("Save prefab: {e}"),
    })?;
    let result = (|| -> std::io::Result<()> {
        if !code.is_empty() {
            file.write_all(MAGIC)?;
            file.write_all(&(code.len() as u32).to_le_bytes())?;
            file.write_all(code.as_bytes())?;
        }
        file.write_all(text.as_bytes())
    })()
    .and_then(|()| file.sync_all());
    drop(file);
    if let Err(e) = result {
        let _ = fs::remove_file(&path);
        return Err(format!("Save prefab: {e}"));
    }
    Ok(())
}
pub fn save(project: &str, scene: &Scene, id: Id, name: &str, source: &str) -> Result<(), String> {
    save_scripted(&project::folder(project)?, scene, id, name, source)
}
#[cfg(test)]
fn instantiate_at(
    root: &Path,
    scene: &mut Scene,
    name: &str,
    world: [f32; 3],
) -> Result<Id, String> {
    load_at(root, scene, name, world).map(|p| p.0)
}
fn load_at(
    root: &Path,
    scene: &mut Scene,
    name: &str,
    world: [f32; 3],
) -> Result<(Id, String), String> {
    check(name)?;
    let path = directory(root, false)?.join(format!("{name}.prefab"));
    let data = package::read_bounded(&path, MAX_BYTES).map_err(|e| format!("Open prefab: {e}"))?;
    let (code, data) = if let Some(rest) = data.strip_prefix(MAGIC) {
        let n = u32::from_le_bytes(
            rest.get(..4)
                .ok_or("Missing prefab length")?
                .try_into()
                .unwrap(),
        ) as usize;
        if n > package::MAX_SCRIPT || rest.len() < 4 + n {
            return Err("Invalid prefab script size".into());
        }
        (
            std::str::from_utf8(&rest[4..4 + n]).map_err(|_| "Invalid script text")?,
            &rest[4 + n..],
        )
    } else {
        ("", data.as_slice())
    };
    let src = package::parse_scene(data).map_err(|e| format!("Invalid prefab: {e}"))?;
    let mut roots = src.iter().filter(|(_, n)| n.parent == 0);
    let Some((id, _)) = roots.next() else {
        return Err("The prefab is empty".into());
    };
    if roots.next().is_some() {
        return Err("A prefab must have one root".into());
    }
    let mut draft = scene.clone();
    let map = copy_branch(&src, id, &mut draft, world)?;
    let inserted = map[&id];
    let code = crate::behavior::remap(code, &map);
    // Keep the result editable and exportable. Do not partially add nodes if
    // the combined scene exceeds a texture, serialized file, or entity limit.
    package::encode(&draft).map_err(|e| e.to_string())?;
    *scene = draft;
    Ok((inserted, code))
}
pub fn instantiate(
    project: &str,
    scene: &mut Scene,
    name: &str,
    world: [f32; 3],
) -> Result<(Id, String), String> {
    load_at(&project::folder(project)?, scene, name, world)
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Scratch(PathBuf);
    impl Scratch {
        fn new(suffix: &str) -> Self {
            let base = std::env::temp_dir().canonicalize().unwrap();
            let root = base.join(format!(
                "nova-prefab-test-{}-{suffix}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir(&root).unwrap();
            Self(root)
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            if self
                .0
                .file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.starts_with("nova-prefab-test-"))
                && self.0.canonicalize().is_ok_and(|s| s == self.0)
                && std::env::temp_dir()
                    .canonicalize()
                    .is_ok_and(|root| self.0.parent() == Some(root.as_path()))
            {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
    }
    #[test]
    fn prefab_subtree_remaps_reverse_ids_and_keeps_authored_transforms() {
        let d = Scratch::new("tree");
        let mut src = Scene::default();
        let child = src.insert(0, "Light").unwrap();
        let parent = src.insert(0, "Ship").unwrap();
        src.get_mut(parent).unwrap().position = [90.; 3];
        let root = src.insert(parent, "Mast").unwrap();
        src.insert(parent, "Cabin").unwrap();
        src.reparent(child, root).unwrap();
        let n = src.get_mut(root).unwrap();
        n.position = [3., 2., 1.];
        n.rotation = [0., 90., 0.];
        n.scale = [2., 3., 4.];
        n.solid = true;
        let n = src.get_mut(child).unwrap();
        n.position = [0., 1., 0.];
        n.velocity = [0.1, 0.2, 0.3];
        n.kind = "PointLight".into();
        save_at(&d.0, &src, root, "Ship mast").unwrap();
        assert_eq!(list_at(&d.0), ["Ship mast"]);
        let mut dst = Scene::default();
        dst.insert(0, "Existing").unwrap();
        let id = instantiate_at(&d.0, &mut dst, "Ship mast", [4., 5., 6.]).unwrap();
        assert_eq!(id, 2);
        assert_eq!(dst.len(), 3);
        let mut expected = src.get(root).unwrap().clone();
        expected.parent = 0;
        expected.position = [4., 5., 6.];
        assert_eq!(dst.get(id).unwrap(), &expected);
        let mut light = src.get(child).unwrap().clone();
        light.parent = id;
        assert_eq!(dst.get(id + 1).unwrap(), &light);
        assert_eq!(
            dst.bake()
                .unwrap()
                .world(id + 1)
                .unwrap()
                .w_axis
                .truncate()
                .to_array(),
            [4., 8., 6.]
        );
    }
    #[test]
    fn scripted_branch_rebinds_only_its_own_behaviors() {
        let d = Scratch::new("script");
        let mut src = Scene::default();
        src.insert(0, "Other").unwrap();
        let root = src.insert(0, "Parent").unwrap();
        src.insert(root, "Child").unwrap();
        let source="let global=1;\n// @node 1\nlet unrelated=1;\n// @node 2\nlet parent=7;\n// @node 3\nlet child=8;";
        save_scripted(&d.0, &src, root, "Kit", source).unwrap();
        let mut dst = Scene::default();
        for i in 0..4 {
            dst.insert(0, &format!("Other{i}")).unwrap();
        }
        for _ in 0..2 {
            let (id, code) = load_at(&d.0, &mut dst, "Kit", [0.; 3]).unwrap();
            assert_eq!(
                code,
                format!(
                    "// @node {id}\nlet parent=7;\n// @node {}\nlet child=8;\n",
                    id + 1
                )
            );
            assert_eq!(dst.get(id + 1).unwrap().parent, id);
        }
    }
    #[test]
    fn repeated_instances_share_geometry_and_keep_independent_edits() {
        let d = Scratch::new("model");
        let mut s = Scene::default();
        let original = s.insert(0, "Fin").unwrap();
        let n = s.get_mut(original).unwrap();
        n.kind = "Mesh".into();
        n.color = [0.6, 0.4, 0.2];
        n.roughness = 0.4;
        n.metallic = 0.7;
        n.tiling = 2.5;
        n.mesh = Some(
            vec![
                [0., 0., 0., 0., 0., 1.],
                [0., 0.5, 0., 0., 0., 1.],
                [0.5, 0., 0., 0., 0., 1.],
            ]
            .into(),
        );
        n.texture = Some(vec![190; 256 * 256 * 4].into());
        save_at(&d.0, &s, original, "Fin").unwrap();
        let mut dst = Scene::default();
        let first = instantiate_at(&d.0, &mut dst, "Fin", [0.; 3]).unwrap();
        let second = instantiate_at(&d.0, &mut dst, "Fin", [1.; 3]).unwrap();
        let a = dst.get(first).unwrap();
        let b = dst.get(second).unwrap();
        assert_eq!(a, s.get(original).unwrap());
        assert!(Arc::ptr_eq(
            a.texture.as_ref().unwrap(),
            b.texture.as_ref().unwrap()
        ));
        assert!(Arc::ptr_eq(
            a.mesh.as_ref().unwrap(),
            b.mesh.as_ref().unwrap()
        ));
        dst.get_mut(second).unwrap().color = [0.; 3];
        assert_ne!(
            dst.get(first).unwrap().color,
            dst.get(second).unwrap().color
        );
        assert_eq!(Scene::decode(&dst.try_encode().unwrap()).unwrap(), dst);
    }
    #[test]
    fn prefab_paths_are_safe_and_failures_leave_scene_and_library_unchanged() {
        let d = Scratch::new("rollback");
        let mut s = Scene::default();
        let id = s.insert(0, "A").unwrap();
        let other = s.insert(0, "B").unwrap();
        assert!(save_at(&d.0, &s, id, "../bad").is_err());
        assert!(save_at(&d.0, &s, 0, "Bad root").is_err());
        save_at(&d.0, &s, id, "Kit").unwrap();
        let dir = d.0.join("Prefabs");
        let bytes = fs::read(dir.join("Kit.prefab")).unwrap();
        assert!(save_at(&d.0, &s, other, "Kit").is_err());
        assert_eq!(fs::read(dir.join("Kit.prefab")).unwrap(), bytes);
        fs::write(dir.join("Broken.prefab"), "not a scene").unwrap();
        fs::write(dir.join("Multiple.prefab"), s.encode()).unwrap();
        fs::write(dir.join("Empty.prefab"), Scene::default().encode()).unwrap();
        let untouched = s.clone();
        for bad in ["Multiple", "Empty", "Broken", "../Kit", "absent"] {
            assert!(instantiate_at(&d.0, &mut s, bad, [0.; 3]).is_err());
        }
        assert!(instantiate_at(&d.0, &mut s, "Kit", [f32::NAN; 3]).is_err());
        assert_eq!(s, untouched);
    }
}
