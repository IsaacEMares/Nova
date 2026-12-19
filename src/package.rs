//! Scene storage and a portable player format. A game is a copy of the current
//! binary with a UTF-8 title, scene, optional Rhai source and fixed-size footer.
//! The player needs no external script, loader or project directory.
use crate::Scene;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 16] = b"SceneLab-Game-v1";
// Preserve the v1 footer and decode a plain scene for classic exports. Packages
// containing a program add this envelope before the authored scene payload.
const PROGRAM: &[u8; 16] = b"\0NOVA-PROGRAM-v1";
const HEADER: usize = PROGRAM.len() + 1 + 4;
pub(crate) const MAX_SCRIPT: usize = 256 * 1024;
const FOOTER_LEN: u64 = 4 + 8 + 8 + 16; // name bytes, scene bytes, checksum, magic
pub(crate) const MAX_SCENE: u64 = 32 * 1024 * 1024;
const MAX_NODES: usize = 250_000;
const NAME_LIMIT: usize = 80;

pub(crate) fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, message.into())
}

pub(crate) fn check_name(name: &str) -> io::Result<()> {
    if name.is_empty()
        || name.trim() != name
        || name.encode_utf16().count() > NAME_LIMIT
        || !name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
    {
        return Err(invalid(
            "Use 1–80 letters, digits, spaces, hyphens or underscores. Remove spaces at the ends.",
        ));
    }
    if reserved_name(name) {
        return Err(invalid("This name is reserved by Windows."));
    }
    Ok(())
}

pub(crate) fn reserved_name(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|prefix| {
        upper
            .strip_prefix(prefix)
            .is_some_and(|s| s.chars().count() == 1 && "0123456789¹²³".contains(s))
    })
}

fn directory(exe: &Path, folder: &str, create: bool) -> io::Result<PathBuf> {
    child_dir(
        exe.parent()
            .ok_or_else(|| invalid("Missing application folder"))?,
        folder,
        create,
    )
}

pub(crate) fn child_dir(base: &Path, folder: &str, create: bool) -> io::Result<PathBuf> {
    check_name(folder)?;
    let dir = base.join(folder);
    if create {
        if let Err(e) = fs::create_dir(&dir) {
            if e.kind() != ErrorKind::AlreadyExists {
                return Err(e);
            }
        }
    }
    let meta = fs::symlink_metadata(&dir)?;
    if !meta.is_dir() || redirected(&meta) {
        return Err(invalid(format!("{} must be a local folder", dir.display())));
    }
    Ok(dir)
}

pub(crate) fn redirected(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0 // FILE_ATTRIBUTE_REPARSE_POINT
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}

fn check_scene_size(data: &str) -> io::Result<()> {
    if data.len() as u64 > MAX_SCENE || data.lines().count() > MAX_NODES + 1 {
        return Err(invalid("Scene exceeds 32 MiB or 250,000 nodes"));
    }
    Ok(())
}

pub(crate) fn encode(scene: &Scene) -> io::Result<String> {
    let data = scene.try_encode().map_err(invalid)?;
    check_scene_size(&data)?;
    Ok(data)
}

fn bytes_from_file(path: &Path) -> io::Result<Vec<u8>> {
    read_bounded(path, MAX_SCENE)
}
pub(crate) fn read_bounded(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() || redirected(&meta) || meta.len() > limit {
        return Err(invalid(format!(
            "Expected a regular file up to {limit} bytes"
        )));
    }
    let mut data = Vec::new();
    File::open(path)?.take(limit + 1).read_to_end(&mut data)?;
    if data.len() as u64 > limit {
        return Err(invalid("File too large"));
    }
    Ok(data)
}

pub(crate) fn parse_scene(bytes: &[u8]) -> io::Result<Scene> {
    let text = std::str::from_utf8(bytes).map_err(|_| invalid("Invalid scene text"))?;
    check_scene_size(text)?;
    Scene::decode(text).map_err(invalid)
}

// Write beside the destination and commit by rename. A failed write cannot
// truncate the previous scene. Clean up only a scratch file we created.
pub(crate) fn replace_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let (tmp, mut file) = loop {
        let num = SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp = path.with_extension(format!("{}.{}.tmp", std::process::id(), num));
        match File::create_new(&tmp) {
            Ok(file) => break (tmp, file),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    let write = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file);
    let result = write.and_then(|()| fs::rename(&tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

fn save_at(exe: &Path, name: &str, scene: &Scene) -> io::Result<PathBuf> {
    check_name(name)?;
    let data = encode(scene)?;
    let path = directory(exe, "Scenes", true)?.join(format!("{name}.scene"));
    match bytes_from_file(&path) {
        Ok(old) => replace_file(&path.with_extension("scene.bak"), &old)?,
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    replace_file(&path, data.as_bytes())?;
    Ok(path)
}

fn load_at(exe: &Path, name: &str) -> io::Result<Scene> {
    check_name(name)?;
    let path = directory(exe, "Scenes", false)?.join(format!("{name}.scene"));
    parse_scene(&bytes_from_file(&path)?)
}

fn list_at(exe: &Path) -> io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(directory(exe, "Scenes", false)?)?.flatten() {
        let path = entry.path();
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case(OsStr::new("scene")))
        {
            continue;
        }
        let Some(name) = path.file_stem().and_then(OsStr::to_str) else {
            continue;
        };
        if check_name(name).is_ok()
            && fs::symlink_metadata(&path).is_ok_and(|m| m.is_file() && !redirected(&m))
        {
            names.push(name.to_owned());
        }
    }
    names.sort_by_cached_key(|s| s.to_lowercase());
    Ok(names)
}

// FNV-1a detects accidental corruption. This is not a signature.
fn checksum(name: &[u8], data: &[u8]) -> u64 {
    name.iter()
        .chain(data)
        .fold(0xcbf29ce484222325u64, |hash, &byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
        })
}

struct Footer {
    prefix: u64,
    title_len: usize,
    data_len: usize,
    checksum: u64,
}
fn footer(file: &mut File) -> io::Result<Option<Footer>> {
    let len = file.metadata()?.len();
    if len < FOOTER_LEN {
        return Ok(None);
    }
    file.seek(SeekFrom::End(-(FOOTER_LEN as i64)))?;
    let mut bytes = [0u8; FOOTER_LEN as usize];
    file.read_exact(&mut bytes)?;
    if &bytes[20..] != MAGIC {
        return Ok(None);
    }
    let title_len = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as u64;
    let data_len = u64::from_le_bytes(bytes[4..12].try_into().unwrap());
    let checksum = u64::from_le_bytes(bytes[12..20].try_into().unwrap());
    // Bound every length before doing arithmetic, seeking or allocating.
    if title_len == 0
        || title_len > (4 * NAME_LIMIT) as u64
        || data_len == 0
        || data_len > MAX_SCENE + (HEADER + MAX_SCRIPT) as u64
        || title_len + data_len >= len - FOOTER_LEN
    {
        return Err(invalid("Invalid game package lengths"));
    }
    Ok(Some(Footer {
        prefix: len - FOOTER_LEN - title_len - data_len,
        title_len: title_len as usize,
        data_len: data_len as usize,
        checksum,
    }))
}

pub type EmbeddedGame = (String, Scene, String, bool);

fn embedded_game_at(path: &Path) -> io::Result<Option<EmbeddedGame>> {
    let mut exe = File::open(path)?;
    let Some(f) = footer(&mut exe)? else {
        return Ok(None);
    };
    exe.seek(SeekFrom::Start(f.prefix))?;
    let mut title = vec![0; f.title_len];
    let mut data = vec![0; f.data_len];
    exe.read_exact(&mut title)?;
    exe.read_exact(&mut data)?;
    if checksum(&title, &data) != f.checksum {
        return Err(invalid("Damaged game package"));
    }
    let name = String::from_utf8(title).map_err(|_| invalid("Invalid title encoding"))?;
    check_name(&name)?;
    let (scene, source, scripted) = if data.starts_with(PROGRAM) {
        let header = data
            .get(..HEADER)
            .ok_or_else(|| invalid("Incomplete script header"))?;
        let scripted = match header[PROGRAM.len()] {
            0 => false,
            1 => true,
            _ => return Err(invalid("Invalid game mode")),
        };
        let n = u32::from_le_bytes(header[HEADER - 4..].try_into().unwrap()) as usize;
        if n > MAX_SCRIPT || n >= data.len() - HEADER {
            return Err(invalid("Invalid script length"));
        }
        let src = std::str::from_utf8(&data[HEADER..HEADER + n])
            .map_err(|_| invalid("Invalid script encoding"))?;
        (parse_scene(&data[HEADER + n..])?, src.to_owned(), scripted)
    } else {
        (parse_scene(&data)?, String::new(), false)
    };
    Ok(Some((name, scene, source, scripted)))
}

#[allow(dead_code)]
fn embedded_at(path: &Path) -> io::Result<Option<(String, Scene)>> {
    Ok(embedded_game_at(path)?.map(|(title, scene, _, _)| (title, scene)))
}
fn export_at(exe: &Path, name: &str, scene: &Scene) -> io::Result<PathBuf> {
    export_game_at(exe, name, scene, "", false)
}

fn export_game_at(
    exe: &Path,
    name: &str,
    scene: &Scene,
    script: &str,
    scripted: bool,
) -> io::Result<PathBuf> {
    check_name(name)?;
    if scripted && script.len() > MAX_SCRIPT {
        return Err(invalid("Script exceeds 256 KiB"));
    }
    let mut data = encode(scene)?.into_bytes();
    // Both the editor and --export-demo use this path. Disabled drafts belong
    // only to the project, and failed scripts must leave no output file.
    if scripted {
        crate::script::check(script, scene).map_err(invalid)?;
        let mut payload = Vec::with_capacity(HEADER + script.len() + data.len());
        payload.extend_from_slice(PROGRAM);
        payload.push(u8::from(scripted));
        payload.extend_from_slice(&(script.len() as u32).to_le_bytes());
        payload.extend_from_slice(script.as_bytes());
        payload.append(&mut data);
        data = payload;
    }
    let mut source = File::open(exe)?;
    // A second export of a packaged game must not nest the old scene.
    let prefix = match footer(&mut source)? {
        Some(old) => old.prefix,
        None => source.metadata()?.len(),
    };
    source.rewind()?;
    let dir = directory(exe, "Exports", true)?;
    let mut suffix = 1u32;
    let (path, mut out) = loop {
        let title = if suffix == 1 {
            name.to_owned()
        } else {
            format!("{name} {suffix}")
        };
        let path = dir.join(format!("{title}.exe"));
        match File::create_new(&path) {
            Ok(out) => break (path, out),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                suffix = suffix
                    .checked_add(1)
                    .ok_or_else(|| invalid("No available filename"))?;
            }
            Err(e) => return Err(e),
        }
    };
    let result = (|| -> io::Result<()> {
        if io::copy(&mut source.take(prefix), &mut out)? != prefix {
            return Err(invalid("Incomplete application copy"));
        }
        out.write_all(name.as_bytes())?;
        out.write_all(&data)?;
        out.write_all(&(name.len() as u32).to_le_bytes())?;
        out.write_all(&(data.len() as u64).to_le_bytes())?;
        out.write_all(&checksum(name.as_bytes(), &data).to_le_bytes())?;
        out.write_all(MAGIC)?;
        out.sync_all()
    })();
    drop(out);
    if let Err(e) = result {
        let _ = fs::remove_file(&path);
        return Err(e);
    }
    Ok(path)
}

pub fn embedded_game() -> Result<Option<EmbeddedGame>, String> {
    std::env::current_exe()
        .and_then(|exe| embedded_game_at(&exe))
        .map_err(|e| format!("Game package: {e}"))
}
pub fn exports_folder() -> Result<PathBuf, String> {
    std::env::current_exe()
        .and_then(|exe| directory(&exe, "Exports", true))
        .map_err(|e| format!("Open exports: {e}"))
}
pub fn export_game(
    name: &str,
    scene: &Scene,
    script: &str,
    scripted: bool,
) -> Result<PathBuf, String> {
    std::env::current_exe()
        .and_then(|exe| export_game_at(&exe, name, scene, script, scripted))
        .map_err(|e| format!("Export: {e}"))
}
#[allow(dead_code)]
pub fn embedded() -> Result<Option<(String, Scene)>, String> {
    std::env::current_exe()
        .and_then(|exe| embedded_at(&exe))
        .map_err(|e| format!("Game package: {e}"))
}
#[allow(dead_code)]
pub fn save(name: &str, scene: &Scene) -> Result<PathBuf, String> {
    std::env::current_exe()
        .and_then(|exe| save_at(&exe, name, scene))
        .map_err(|e| format!("Save: {e}"))
}
#[allow(dead_code)]
pub fn load(name: &str) -> Result<Scene, String> {
    std::env::current_exe()
        .and_then(|exe| load_at(&exe, name))
        .map_err(|e| format!("Load: {e}"))
}
#[allow(dead_code)]
pub fn list() -> Vec<String> {
    std::env::current_exe()
        .and_then(|exe| list_at(&exe))
        .unwrap_or_default()
}
#[allow(dead_code)]
pub fn export(name: &str, scene: &Scene) -> Result<PathBuf, String> {
    std::env::current_exe()
        .and_then(|exe| export_at(&exe, name, scene))
        .map_err(|e| format!("Export: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fixture {
        exe: PathBuf,
    }
    impl Fixture {
        fn new(tag: &str) -> Self {
            let root = std::env::temp_dir().canonicalize().unwrap();
            let dir = root.join(format!(
                "scene-lab-{}-{tag}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir(&dir).unwrap();
            let exe = dir.join("Studio.exe");
            fs::write(&exe, [0x42; 128]).unwrap();
            Self { exe }
        }
        fn scene() -> Scene {
            let mut scene = Scene::default();
            scene.insert(0, "Harbor").unwrap();
            scene
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let Some(dir) = self.exe.parent() else { return };
            let Ok(root) = std::env::temp_dir().canonicalize() else {
                return;
            };
            if dir.parent() == Some(root.as_path())
                && dir
                    .file_name()
                    .and_then(OsStr::to_str)
                    .is_some_and(|s| s.starts_with("scene-lab-"))
                && dir.canonicalize().is_ok_and(|path| path == dir)
            {
                let _ = fs::remove_dir_all(dir);
            }
        }
    }
    #[test]
    fn windows_names() {
        for bad in [
            "",
            "..",
            "Dir/name",
            "A\\Name",
            "C:game",
            " leading",
            "trailing ",
            "a.b",
            "a\n",
            "aux",
            "LPT1",
            "cOm²",
            "NUL",
            "con",
            "prn",
        ] {
            assert!(check_name(bad).is_err(), "{bad}");
        }
        for name in ["Harbor 2", "test-demo_3", "COM10", "Pier Å"] {
            assert!(check_name(name).is_ok())
        }
        assert!(check_name(&"a".repeat(81)).is_err());
    }
    #[test]
    fn scene_save_backup_restore_and_list() {
        let f = Fixture::new("save");
        let mut scene = Fixture::scene();
        let path = save_at(&f.exe, "Rainier", &scene).unwrap();
        let backup = path.with_extension("scene.bak");
        assert!(!backup.exists());
        scene.insert(1, "Wharf").unwrap();
        save_at(&f.exe, "Rainier", &scene).unwrap();
        assert_eq!(load_at(&f.exe, "Rainier").unwrap(), scene);
        assert_eq!(
            fs::read_to_string(&backup).unwrap(),
            Fixture::scene().encode()
        );
        save_at(&f.exe, "Rainier", &Fixture::scene()).unwrap();
        assert_eq!(fs::read_to_string(&backup).unwrap(), scene.encode());
        save_at(&f.exe, "alpha", &scene).unwrap();
        assert_eq!(list_at(&f.exe).unwrap(), ["alpha", "Rainier"]);
        scene.get_mut(1).unwrap().position[0] = f32::NAN;
        assert!(save_at(&f.exe, "Rainier", &scene).is_err());
        assert_eq!(load_at(&f.exe, "Rainier").unwrap(), Fixture::scene());
    }
    #[test]
    fn independent_exports_and_repack() {
        let f = Fixture::new("game");
        let scene = Fixture::scene();
        assert!(embedded_at(&f.exe).unwrap().is_none());
        let first = export_at(&f.exe, "Pier Å", &scene).unwrap();
        let second = export_at(&f.exe, "Pier Å", &Scene::default()).unwrap();
        assert_eq!(second.file_name().unwrap(), "Pier Å 2.exe");
        assert_eq!(
            embedded_at(&first).unwrap(),
            Some(("Pier Å".to_string(), scene.clone()))
        );
        assert_eq!(embedded_at(&second).unwrap().unwrap().1, Scene::default());
        let again = export_at(&first, "Pier Å", &scene).unwrap();
        assert_eq!(fs::read(first).unwrap(), fs::read(again).unwrap());
    }
    #[test]
    fn programs_preserve_mode_and_active_source() {
        let f = Fixture::new("rhai");
        let scene = Fixture::scene();
        let src = "let count = 2;\nfn update(){ message(\"Pier Å\"); }";
        for (text, mode) in [("", false), ("", true), (src, true)] {
            let path = export_game_at(&f.exe, "Voyage", &scene, text, mode).unwrap();
            let expected = ("Voyage".into(), scene.clone(), text.into(), mode);
            assert_eq!(embedded_game_at(&path).unwrap(), Some(expected));
            let repacked = export_game_at(&path, "New", &scene, "fn update() {}", true).unwrap();
            assert_eq!(
                embedded_game_at(&repacked).unwrap().unwrap().2,
                "fn update() {}"
            );
        }
        assert!(
            export_game_at(&f.exe, "Too big", &scene, &"x".repeat(MAX_SCRIPT + 1), true).is_err()
        );
    }
    #[test]
    fn disabled_drafts_are_neither_executed_nor_embedded() {
        let f = Fixture::new("classic");
        let scene = Fixture::scene();
        let draft = "fn on_start(){ target(\"Private draft\"); }";
        let path = export_game_at(&f.exe, "Classic", &scene, draft, false).unwrap();
        let plain = export_at(&f.exe, "Classic", &scene).unwrap();
        assert_eq!(fs::read(&path).unwrap(), fs::read(plain).unwrap());
        assert_eq!(
            embedded_game_at(&path).unwrap(),
            Some(("Classic".into(), scene, String::new(), false))
        );
    }
    #[test]
    fn bad_first_update_leaves_no_export_or_scene_edits() {
        let f = Fixture::new("first-update");
        let scene = Fixture::scene();
        let bad = r#"
            fn on_start() { translate("Harbor", 1, 2, 3); }
            fn update() { target("Missing"); }
        "#;
        let err = export_game_at(&f.exe, "Broken", &scene, bad, true).unwrap_err();
        assert!(err.to_string().contains("update:"));
        assert!(!f.exe.parent().unwrap().join("Exports").exists());
        assert_eq!(scene, Fixture::scene());
    }
    #[test]
    fn malformed_game_rejected_before_use() {
        let f = Fixture::new("bad");
        let path = export_at(&f.exe, "Game", &Fixture::scene()).unwrap();
        let mut data = fs::read(&path).unwrap();
        data[129] ^= 1;
        fs::write(&path, &data).unwrap();
        assert!(embedded_at(&path).is_err());
        let offset = data.len() - FOOTER_LEN as usize;
        data[offset + 4..offset + 12].copy_from_slice(&u64::MAX.to_le_bytes());
        fs::write(&path, &data).unwrap();
        assert!(embedded_at(&path).is_err());
    }
}
