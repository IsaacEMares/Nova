//! Named Nova projects live beside the editor. The empty project is the
//! original loose Scenes folder, so opening an older level needs no migration.
use crate::{
    package::{
        check_name, child_dir, encode, invalid, parse_scene, read_bounded, redirected,
        replace_file, reserved_name, MAX_SCENE, MAX_SCRIPT,
    },
    Scene,
};
use std::{
    fs::{self, File},
    io::{self, ErrorKind, Write},
    path::{Path, PathBuf},
};

type Level = (Scene, String, bool);
type R<T> = Result<T, String>;
fn root() -> io::Result<PathBuf> {
    let mut exe = std::env::current_exe()?;
    if !exe.pop() {
        return Err(invalid("Cannot find Nova's directory"));
    }
    Ok(exe)
}

fn directory(root: &Path, project: &str, create: bool) -> io::Result<PathBuf> {
    if project.is_empty() {
        return Ok(root.into());
    }
    check_name(project)?;
    child_dir(&child_dir(root, "Projects", create)?, project, create)
}

fn names(path: &Path, filter: impl Fn(&Path, &fs::Metadata) -> Option<String>) -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(items) = fs::read_dir(path) {
        for item in items.flatten() {
            let path = item.path();
            if let Ok(meta) = fs::symlink_metadata(&path) {
                if !redirected(&meta) {
                    if let Some(name) = filter(&path, &meta) {
                        out.push(name)
                    }
                }
            }
        }
    }
    out.sort_by_cached_key(|s| s.to_lowercase());
    out.dedup();
    out
}
fn projects_at(root: &Path) -> Vec<String> {
    let Ok(dir) = child_dir(root, "Projects", false) else {
        return Vec::new();
    };
    names(&dir, |p, m| {
        let name = p.file_name()?.to_str()?;
        (m.is_dir() && check_name(name).is_ok()).then(|| name.to_owned())
    })
}
pub fn list() -> Vec<String> {
    root().map(|r| projects_at(&r)).unwrap_or_default()
}

fn create_at(root: &Path, name: &str) -> io::Result<PathBuf> {
    check_name(name)?;
    let dirs = child_dir(root, "Projects", true)?;
    let project = dirs.join(name);
    fs::create_dir(&project).map_err(|e| {
        if e.kind() == ErrorKind::AlreadyExists {
            invalid("That project already exists")
        } else {
            e
        }
    })?;
    for folder in ["Scenes", "Scripts", "Assets"] {
        child_dir(&project, folder, true)?;
    }
    Ok(project)
}
pub fn create(project: &str) -> R<PathBuf> {
    root()
        .and_then(|r| create_at(&r, project))
        .map_err(|e| format!("New project: {e}"))
}
pub fn folder(project: &str) -> R<PathBuf> {
    root()
        .and_then(|r| directory(&r, project, false))
        .map_err(|e| format!("Open project: {e}"))
}

fn scenes_at(dir: &Path) -> Vec<String> {
    let Ok(folder) = child_dir(dir, "Scenes", false) else {
        return Vec::new();
    };
    names(&folder, |p, m| {
        let stem = p.file_stem()?.to_str()?;
        let ext = p.extension()?.to_str()?;
        (m.is_file()
            && check_name(stem).is_ok()
            && (ext.eq_ignore_ascii_case("scene") || ext.eq_ignore_ascii_case("pending")))
        .then(|| stem.to_owned())
    })
}
pub fn scenes(project: &str) -> Vec<String> {
    folder(project).map(|p| scenes_at(&p)).unwrap_or_default()
}

// A committed journal contains every byte needed to finish an interrupted
// write. A single scene's files are always updated under the same file lock.
// Old hashes allow recovery to distinguish a partially applied save from
// external edits that happened after a crash.
const TAG: &[u8] = b"NOVA-SAVE-1\n";
const LIMITS: [u64; 3] = [MAX_SCENE, MAX_SCRIPT as u64, 32];
const EXT: [&str; 3] = ["scene", "rhai", "mode"];
const MAX_PENDING: u64 = MAX_SCENE + MAX_SCRIPT as u64 + 512;
fn hash(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .fold(0xcbf29ce484222325u64, |v, b| {
            (v ^ *b as u64).wrapping_mul(0x100000001b3)
        })
        .max(1)
}
fn optional(path: &Path, limit: u64) -> io::Result<Option<Vec<u8>>> {
    match read_bounded(path, limit) {
        Ok(data) => Ok(Some(data)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
fn encode_journal(old: &[Option<Vec<u8>>; 3], new: [&[u8]; 3]) -> Vec<u8> {
    let mut out = Vec::from(TAG);
    for (prev, next) in old.iter().zip(new) {
        out.extend(prev.as_deref().map_or(0, hash).to_le_bytes());
        out.extend((next.len() as u64).to_le_bytes());
        out.extend(next);
    }
    out.extend(hash(&out).to_le_bytes());
    out
}
fn number(data: &mut &[u8]) -> io::Result<u64> {
    let Some((num, rest)) = data.split_at_checked(8) else {
        return Err(invalid("Incomplete journal"));
    };
    *data = rest;
    Ok(u64::from_le_bytes(num.try_into().unwrap()))
}
fn journal_data(data: &[u8]) -> io::Result<([u64; 3], [&[u8]; 3])> {
    if data.len() < TAG.len() + 8 || !data.starts_with(TAG) {
        return Err(invalid("Unknown save journal"));
    }
    let (body, end) = data.split_at(data.len() - 8);
    if hash(body).to_le_bytes() != end {
        return Err(invalid(
            "Damaged save journal. Check Backups for this scene.",
        ));
    }
    let mut remaining = &body[TAG.len()..];
    let mut old = [0; 3];
    let mut new: [&[u8]; 3] = [&[]; 3];
    for i in 0..3 {
        old[i] = number(&mut remaining)?;
        let len = number(&mut remaining)?;
        if len > LIMITS[i] || len > remaining.len() as u64 {
            return Err(invalid("Damaged save journal length"));
        }
        (new[i], remaining) = remaining.split_at(len as usize);
    }
    if !remaining.is_empty() {
        return Err(invalid("Unexpected journal contents"));
    }
    Ok((old, new))
}
fn source(bytes: Vec<u8>) -> io::Result<String> {
    let mut s = String::from_utf8(bytes).map_err(|_| invalid("Script must be UTF-8"))?;
    if s.starts_with('\u{feff}') {
        s.remove(0);
    }
    Ok(s)
}
fn mode(bytes: &[u8]) -> io::Result<bool> {
    match std::str::from_utf8(bytes).unwrap_or("?").trim() {
        "scripted" => Ok(true),
        "classic" => Ok(false),
        _ => Err(invalid("Unknown game mode")),
    }
}
struct Files {
    paths: [PathBuf; 3],
    pending: PathBuf,
}
impl Files {
    fn open(dir: &Path, name: &str, create: bool) -> io::Result<Self> {
        check_name(name)?;
        let scenes = child_dir(dir, "Scenes", create)?;
        let scripts = match child_dir(dir, "Scripts", create) {
            Ok(path) => path,
            Err(e) if e.kind() == ErrorKind::NotFound && !create => dir.join("Scripts"),
            Err(e) => return Err(e),
        };
        Ok(Self {
            paths: [
                scenes.join(format!("{name}.scene")),
                scripts.join(format!("{name}.rhai")),
                scripts.join(format!("{name}.mode")),
            ],
            pending: scenes.join(format!("{name}.pending")),
        })
    }
    fn lock(&self) -> io::Result<File> {
        let path = self.pending.with_extension("lock");
        if let Ok(meta) = fs::symlink_metadata(&path) {
            if !meta.is_file() || redirected(&meta) || meta.len() != 0 {
                return Err(invalid("Invalid scene lock file"));
            }
        }
        let f = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)?;
        f.try_lock()
            .map_err(|_| invalid("This scene is being saved by another editor"))?;
        Ok(f)
    }
    fn previous(&self) -> io::Result<[Option<Vec<u8>>; 3]> {
        Ok([
            optional(&self.paths[0], LIMITS[0])?,
            optional(&self.paths[1], LIMITS[1])?,
            optional(&self.paths[2], LIMITS[2])?,
        ])
    }
    fn apply(&self, current: &[Option<Vec<u8>>; 3], new: [&[u8]; 3]) -> io::Result<()> {
        for i in [1, 2, 0] {
            if current[i].as_deref() != Some(new[i]) {
                replace_file(&self.paths[i], new[i])?
            }
        }
        fs::remove_file(&self.pending)
    }
    fn recover(&self) -> io::Result<()> {
        let Some(data) = optional(&self.pending, MAX_PENDING)? else {
            return Ok(());
        };
        let (expected, new) = journal_data(&data)?;
        parse_scene(new[0])?;
        std::str::from_utf8(new[1]).map_err(|_| invalid("Journal script must be UTF-8"))?;
        mode(new[2])?;
        let current = self.previous()?;
        for i in 0..3 {
            let bytes = current[i].as_deref();
            if bytes != Some(new[i]) && bytes.map_or(0, hash) != expected[i] {
                return Err(invalid(format!("External edit conflicts with a pending save. Review {} and Backups before retrying.",self.paths[i].display())));
            }
        }
        self.apply(&current, new)
    }
}
fn backup(dir: &Path, name: &str, current: &[Option<Vec<u8>>; 3]) -> io::Result<()> {
    if current.iter().all(Option::is_none) {
        return Ok(());
    }
    let backups = child_dir(&child_dir(dir, "Backups", true)?, name, true)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    for idx in 0..1000 {
        let rev = backups.join(format!("{stamp}-{idx:03}"));
        match fs::create_dir(&rev) {
            Ok(()) => {}
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
        // Publish the .scene last. The picker uses it as a completion marker.
        for (old, ext) in current.iter().zip(EXT).rev() {
            if let Some(bytes) = old {
                replace_file(&rev.join(format!("{name}.{ext}")), bytes)?;
            }
        }
        return Ok(());
    }
    Err(invalid("Could not reserve a backup folder"))
}
fn save_at(
    root: &Path,
    project: &str,
    name: &str,
    scene: &Scene,
    script: &str,
    scripted: bool,
) -> io::Result<PathBuf> {
    check_name(name)?;
    if script.len() > MAX_SCRIPT {
        return Err(invalid("Script exceeds 256 KiB"));
    }
    let data = encode(scene)?;
    let dir = directory(root, project, true)?;
    let f = Files::open(&dir, name, true)?;
    let _lock = f.lock()?;
    f.recover()?;
    let current = f.previous()?;
    let next: [&[u8]; 3] = [
        data.as_bytes(),
        script.as_bytes(),
        if scripted { b"scripted" } else { b"classic" },
    ];
    if next
        .iter()
        .zip(&current)
        .all(|(a, b)| Some(*a) == b.as_deref())
    {
        return Ok(f.paths[0].clone());
    }
    backup(&dir, name, &current)?;
    replace_file(&f.pending, &encode_journal(&current, next))?;
    f.apply(&current, next).map_err(|e| {
        invalid(format!(
            "Save is pending. Close other editors and reopen this scene to complete it. {e}"
        ))
    })?;
    Ok(f.paths[0].clone())
}
pub fn save(project: &str, name: &str, scene: &Scene, script: &str, scripted: bool) -> R<PathBuf> {
    root()
        .and_then(|r| save_at(&r, project, name, scene, script, scripted))
        .map_err(|e| format!("Save scene: {e}"))
}
fn load_at(dir: &Path, name: &str) -> io::Result<Level> {
    let files = Files::open(dir, name, false)?;
    let _lock = files.lock()?;
    files.recover()?;
    read_level(&files.paths)
}
fn read_level(paths: &[PathBuf; 3]) -> io::Result<Level> {
    let scene = parse_scene(&read_bounded(&paths[0], MAX_SCENE)?)?;
    let scripted = optional(&paths[2], LIMITS[2])?
        .map(|v| mode(&v))
        .transpose()?
        .unwrap_or(false);
    let source = match optional(&paths[1], LIMITS[1])? {
        Some(bytes) => source(bytes)?,
        None if !scripted => String::new(),
        None => return Err(invalid("Missing .rhai file for scripted scene")),
    };
    Ok((scene, source, scripted))
}
pub fn load(project: &str, name: &str) -> R<Level> {
    load_at(&folder(project)?, name).map_err(|e| format!("Open scene: {e}"))
}

// Folder IDs contain Unix nanoseconds and a three-digit tie breaker.
fn revision_id(id: &str) -> Option<(u128, u16)> {
    let (stamp, sequence) = id.split_once('-')?;
    if !stamp.bytes().all(|b| b.is_ascii_digit())
        || stamp.len() > 21
        || sequence.len() != 3
        || !sequence.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let value = stamp.parse().ok()?;
    if value >= 253402300800_000_000_000u128 {
        return None;
    }
    Some((value, sequence.parse().ok()?))
}
pub fn revision_label(id: &str) -> String {
    if id == "legacy" {
        return "Legacy backup".into();
    }
    let Some((nanos, _)) = revision_id(id) else {
        return "Invalid backup".into();
    };
    let millis = (nanos / 1_000_000) as u64;
    let mut days = millis / 86_400_000;
    // Gregorian calendar repeats every 400 years.
    let mut year = 1970 + 400 * (days / 146097);
    days %= 146097;
    let leap = |y: u64| y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    loop {
        let length = if leap(year) { 366 } else { 365 };
        if days < length {
            break;
        }
        days -= length;
        year += 1;
    }
    let mut month = 1;
    for n in [
        31,
        if leap(year) { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ] {
        if days < n {
            break;
        }
        days -= n;
        month += 1;
    }
    format!(
        "{year:04}-{month:02}-{:02} {:02}:{:02}:{:02}.{:03} UTC",
        days + 1,
        millis / 3_600_000 % 24,
        millis / 60_000 % 60,
        millis / 1_000 % 60,
        millis % 1_000
    )
}
fn history_dir(dir: &Path, name: &str) -> io::Result<PathBuf> {
    check_name(name)?;
    child_dir(&child_dir(dir, "Backups", false)?, name, false)
}
fn legacy_path(dir: &Path, name: &str) -> io::Result<PathBuf> {
    check_name(name)?;
    Ok(child_dir(dir, "Scenes", false)?.join(format!("{name}.scene.bak")))
}
fn revisions_at(dir: &Path, name: &str) -> Vec<String> {
    let present = |path: &Path| {
        fs::symlink_metadata(path)
            .is_ok_and(|m| m.is_file() && !redirected(&m) && m.len() <= MAX_SCENE)
    };
    let mut result = if let Ok(history) = history_dir(dir, name) {
        names(&history, |p, m| {
            let id = p.file_name()?.to_str()?;
            (m.is_dir() && revision_id(id).is_some() && present(&p.join(format!("{name}.scene"))))
                .then(|| id.to_owned())
        })
    } else {
        Vec::new()
    };
    result.sort_by_cached_key(|id| std::cmp::Reverse(revision_id(id)));
    if legacy_path(dir, name).is_ok_and(|p| present(&p)) {
        result.push("legacy".into());
    }
    result
}
pub fn backups(project: &str, name: &str) -> Vec<String> {
    folder(project)
        .map(|dir| revisions_at(&dir, name))
        .unwrap_or_default()
}
fn revision_at(dir: &Path, name: &str, id: &str) -> io::Result<Level> {
    if id == "legacy" {
        let scene = parse_scene(&read_bounded(&legacy_path(dir, name)?, MAX_SCENE)?)?;
        return Ok((scene, String::new(), false));
    }
    revision_id(id).ok_or_else(|| invalid("Invalid backup ID"))?;
    let rev = child_dir(&history_dir(dir, name)?, id, false)?;
    read_level(&EXT.map(|ext| rev.join(format!("{name}.{ext}"))))
}
/// Read a snapshot into memory. This never acquires a writer lock, recovers a
/// journal, creates new directories, or changes the current scene on disk.
pub fn revision(project: &str, name: &str, revision: &str) -> R<Level> {
    revision_at(&folder(project)?, name, revision).map_err(|e| format!("Open backup: {e}"))
}
pub fn read_script(project: &str, name: &str) -> R<String> {
    let dir = folder(project)?;
    let read = || -> io::Result<String> {
        let files = Files::open(&dir, name, false)?;
        let _lock = files.lock()?;
        files.recover()?;
        source(read_bounded(&files.paths[1], LIMITS[1])?)
    };
    read().map_err(|e| format!("Read script: {e}"))
}

fn asset_limit(filename: &str) -> io::Result<u64> {
    if filename.trim() != filename
        || filename.encode_utf16().count() > 230
        || filename
            .chars()
            .any(|c| c.is_control() || "\\/:*?\"<>|".contains(c))
    {
        return Err(invalid("Invalid asset filename"));
    }
    let Some((prefix, ext)) = filename.rsplit_once('.') else {
        return Err(invalid("Missing asset extension"));
    };
    let device = prefix.split('.').next().unwrap_or_default().trim();
    if device.is_empty() || reserved_name(device) {
        return Err(invalid("Reserved asset filename"));
    }
    match ext.to_ascii_lowercase().as_str() {
        "glb" => Ok(32 * 1024 * 1024),
        "png" | "jpg" | "jpeg" => Ok(16 * 1024 * 1024),
        _ => Err(invalid("Choose GLB, PNG, JPG or JPEG")),
    }
}
fn assets_at(base: &Path) -> Vec<String> {
    let Ok(dir) = child_dir(base, "Assets", false) else {
        return vec![];
    };
    names(&dir, |path, m| {
        let name = path.file_name()?.to_str()?;
        (m.is_file() && m.len() <= asset_limit(name).ok()?).then(|| name.to_owned())
    })
}
pub fn assets(project: &str) -> Vec<String> {
    folder(project).map(|p| assets_at(&p)).unwrap_or_default()
}
fn asset_at(base: &Path, name: &str) -> io::Result<PathBuf> {
    let limit = asset_limit(name)?;
    let path = child_dir(base, "Assets", false)?.join(name);
    let m = fs::symlink_metadata(&path)?;
    if !m.is_file() || redirected(&m) || m.len() > limit {
        return Err(invalid("Unsupported asset or size"));
    }
    Ok(path)
}
pub fn asset_path(project: &str, filename: &str) -> R<PathBuf> {
    asset_at(&folder(project)?, filename).map_err(|e| format!("Open asset: {e}"))
}
fn add_at(base: &Path, src: &Path) -> io::Result<PathBuf> {
    let name = src
        .file_name()
        .and_then(|p| p.to_str())
        .ok_or_else(|| invalid("Missing filename"))?;
    let limit = asset_limit(name)?;
    let bytes = read_bounded(src, limit)?;
    if bytes.is_empty() {
        return Err(invalid("Empty asset file"));
    }
    let dest = child_dir(base, "Assets", true)?;
    let (stem, ext) = name.rsplit_once('.').unwrap();
    for i in 1..=10000 {
        let file = if i == 1 {
            name.to_owned()
        } else {
            format!("{stem} {i}.{ext}")
        };
        asset_limit(&file)?;
        let path = dest.join(file);
        match File::create_new(&path) {
            Ok(mut out) => {
                let result = out.write_all(&bytes).and_then(|()| out.sync_all());
                drop(out);
                if let Err(e) = result {
                    let _ = fs::remove_file(path);
                    return Err(e);
                }
                return Ok(path);
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                if read_bounded(&path, limit).is_ok_and(|prev| prev == bytes) {
                    return Ok(path);
                }
            }
            Err(e) => return Err(e),
        }
    }
    Err(invalid("No available asset name"))
}
pub fn add_asset(project: &str, src: &Path) -> R<PathBuf> {
    root()
        .and_then(|r| directory(&r, project, true))
        .and_then(|base| add_at(&base, src))
        .map_err(|e| format!("Copy asset: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Sandbox(PathBuf);
    impl Sandbox {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().canonicalize().unwrap().join(format!(
                "nova-project-test-{tag}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for Sandbox {
        fn drop(&mut self) {
            if self
                .0
                .file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.starts_with("nova-project-test-"))
                && self.0.canonicalize().is_ok_and(|s| s == self.0)
                && std::env::temp_dir()
                    .canonicalize()
                    .is_ok_and(|root| self.0.parent() == Some(root.as_path()))
            {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
    }
    fn scene(name: &str) -> Scene {
        let mut s = Scene::default();
        s.insert(0, name).unwrap();
        s
    }
    #[test]
    fn isolated_projects_and_revisions() {
        let dir = Sandbox::new("save");
        let r = &dir.0;
        assert!(create_at(r, "..").is_err());
        assert!(create_at(r, "COM1").is_err());
        let first = create_at(r, "Harbor").unwrap();
        assert!(create_at(r, "Harbor").is_err());
        let source = "fn update(){ message(\"⚓\"); }";
        save_at(r, "Harbor", "Main", &scene("A"), source, true).unwrap();
        save_at(r, "Harbor", "Main", &scene("A"), source, true).unwrap();
        assert!(!first.join("Backups").exists());
        save_at(r, "Harbor", "Main", &scene("B"), "next", false).unwrap();
        save_at(r, "Harbor", "Extra", &scene("C"), "", false).unwrap();
        save_at(r, "Delta", "Main", &scene("D"), source, true).unwrap();
        let second = directory(r, "Delta", false).unwrap();
        assert_eq!(projects_at(r), ["Delta", "Harbor"]);
        assert_eq!(scenes_at(&first), ["Extra", "Main"]);
        assert_eq!(scenes_at(&second), ["Main"]);
        assert_eq!(
            load_at(&second, "Main").unwrap(),
            (scene("D"), source.to_owned(), true)
        );
        assert_eq!(
            load_at(&first, "Main").unwrap(),
            (scene("B"), "next".into(), false)
        );
        let rev = fs::read_dir(first.join("Backups/Main"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        assert_eq!(fs::read_to_string(rev.join("Main.rhai")).unwrap(), source);
        assert_eq!(
            fs::read_to_string(rev.join("Main.mode")).unwrap(),
            "scripted"
        );
        assert_eq!(
            fs::read_to_string(rev.join("Main.scene")).unwrap(),
            scene("A").encode()
        );
        assert!(save_at(
            r,
            "Harbor",
            "Main",
            &scene("E"),
            &"x".repeat(MAX_SCRIPT + 1),
            true
        )
        .is_err());
        assert_eq!(
            load_at(&first, "Main").unwrap(),
            (scene("B"), "next".into(), false)
        );
    }
    #[test]
    fn backups_are_newest_first_and_only_read_into_memory() {
        let dir = Sandbox::new("restore");
        let r = &dir.0;
        for (n, text, mode) in [
            ("Original", "v1", true),
            ("Revised", "v2", false),
            ("Latest", "v3", true),
        ] {
            save_at(r, "", "Main", &scene(n), text, mode).unwrap();
        }
        let paths = Files::open(r, "Main", false).unwrap();
        let saved = paths.previous().unwrap();
        let legacy = legacy_path(r, "Main").unwrap();
        fs::write(&legacy, scene("Older").encode()).unwrap();
        let ids = revisions_at(r, "Main");
        assert_eq!(ids.len(), 3);
        assert_eq!(
            revision_at(r, "Main", &ids[0]).unwrap(),
            (scene("Revised"), "v2".to_owned(), false)
        );
        assert_eq!(
            revision_at(r, "Main", &ids[1]).unwrap(),
            (scene("Original"), "v1".to_owned(), true)
        );
        assert_eq!(
            revision_at(r, "Main", &ids[2]).unwrap(),
            (scene("Older"), String::new(), false)
        );
        assert_eq!(paths.previous().unwrap(), saved);
        assert_eq!(revisions_at(r, "Main"), ids);
        for id in [
            "..",
            "2-000/abs",
            "2-000\\abs",
            "2:000",
            "+1-000",
            "1-+00",
            "1-0123",
            "253402300800000000000-001",
        ] {
            assert!(revision_at(r, "Main", id).is_err());
        }
        assert!(revision_at(r, "../Main", &ids[0]).is_err());
        assert!(revision_at(r, "../Main", "legacy").is_err());
        assert_eq!(revision_label("0-000"), "1970-01-01 00:00:00.000 UTC");
        assert_eq!(
            revision_label("951782400123000000-000"),
            "2000-02-29 00:00:00.123 UTC"
        );
        assert_eq!(
            revision_label("253402300799999999999-999"),
            "9999-12-31 23:59:59.999 UTC"
        );
    }
    #[test]
    fn legacy_read_and_missing_scripts() {
        let dir = Sandbox::new("legacy");
        let r = &dir.0;
        fs::create_dir(r.join("Scenes")).unwrap();
        fs::write(
            r.join("Scenes/A.scene"),
            "scene-v1 2\n1 0 0 0 0 0 0 0 Dock\n",
        )
        .unwrap();
        assert_eq!(scenes_at(r), ["A"]);
        assert_eq!(load_at(r, "A").unwrap().1, "");
        assert!(!load_at(r, "A").unwrap().2);
        save_at(r, "", "A", &scene("A"), "test", true).unwrap();
        fs::remove_file(r.join("Scripts/A.rhai")).unwrap();
        assert!(load_at(r, "A").is_err());
        fs::write(r.join("Scripts/A.rhai"), "\u{FEFF}ok").unwrap();
        assert_eq!(load_at(r, "A").unwrap().1, "ok");
    }
    #[test]
    fn interrupted_save_rolls_forward_and_respects_external_edits() {
        let dir = Sandbox::new("pending");
        let r = &dir.0;
        save_at(r, "", "Level", &scene("A"), "old", false).unwrap();
        let files = Files::open(r, "Level", true).unwrap();
        let b = scene("B").encode();
        let pending = encode_journal(
            &files.previous().unwrap(),
            [b.as_bytes(), b"new", b"scripted"],
        );
        fs::write(&files.pending, &pending).unwrap();
        fs::write(&files.paths[1], "new").unwrap();
        assert_eq!(scenes_at(r), ["Level"]);
        assert_eq!(
            load_at(r, "Level").unwrap(),
            (scene("B"), "new".into(), true)
        );
        assert!(!files.pending.exists());
        fs::write(&files.pending, &pending).unwrap();
        fs::write(&files.paths[1], "unrelated external edit").unwrap();
        assert!(load_at(r, "Level").is_err());
        assert_eq!(
            fs::read_to_string(&files.paths[1]).unwrap(),
            "unrelated external edit"
        );
        let mut damaged = pending.clone();
        damaged[19] ^= 1;
        assert!(journal_data(&damaged).is_err());
        assert!(journal_data(&pending[..15]).is_err());
    }
    #[test]
    fn safe_asset_copies_and_collision_handling() {
        let dir = Sandbox::new("assets");
        let r = &dir.0;
        for name in [
            "../x.glb",
            "..\\x.glb",
            "A:abc.png",
            "aux.png",
            "CONIN$.JPEG",
            "A.jpg.exe",
            "X?.glb",
        ] {
            assert!(asset_limit(name).is_err(), "{name}");
        }
        for name in ["hull.v1.GLB", "Sail (1).JpEg", "Brass.jpg", "Étoile.png"] {
            assert!(asset_limit(name).is_ok(), "{name}");
        }
        let original = r.join("hull.v1.GLB");
        fs::write(&original, "A").unwrap();
        let a = add_at(r, &original).unwrap();
        assert_eq!(a, add_at(r, &original).unwrap());
        assert_eq!(a, add_at(r, &a).unwrap());
        fs::write(&original, "B").unwrap();
        let b = add_at(r, &original).unwrap();
        assert_eq!(a, asset_at(r, "hull.v1.GLB").unwrap());
        assert_eq!(b.file_name().unwrap(), "hull.v1 2.GLB");
        assert_eq!(fs::read(a).unwrap(), b"A");
        assert_eq!(fs::read(b).unwrap(), b"B");
        assert_eq!(assets_at(r), ["hull.v1 2.GLB", "hull.v1.GLB"]);
        let oversized = r.join("heavy.png");
        File::create(&oversized)
            .unwrap()
            .set_len(16 * 1024 * 1024 + 1)
            .unwrap();
        assert!(add_at(r, &oversized).is_err());
    }
}
