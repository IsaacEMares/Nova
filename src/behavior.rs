//! Object blocks travel with scene branches. A scene undo swaps only the
//! affected blocks, leaving edits to the rest of the document intact.
use super::*;
use std::collections::HashMap;

pub fn marker(line: &str) -> Option<Id> {
    line.trim()
        .strip_prefix("// @node ")?
        .trim()
        .parse::<Id>()
        .ok()
        .filter(|id| *id != 0)
}
fn parts(source: &str) -> impl Iterator<Item = (Id, &str)> {
    let mut starts = vec![(0, 0)];
    let mut at = 0;
    for line in source.split_inclusive('\n') {
        if let Some(id) = marker(line) {
            starts.push((id, at));
        }
        at += line.len();
    }
    let mut start = starts.into_iter().peekable();
    std::iter::from_fn(move || {
        let (id, i) = start.next()?;
        let end = start.peek().map_or(source.len(), |p| p.1);
        Some((id, &source[i..end]))
    })
}

pub fn remap(source: &str, map: &HashMap<Id, Id>) -> String {
    let mut out = String::new();
    for (id, part) in parts(source) {
        if let Some(new) = map.get(&id) {
            out.push_str(&format!("// @node {new}\n"));
            if let Some((_, body)) = part.split_once('\n') {
                out.push_str(body);
            }
            if !out.ends_with('\n') {
                out.push('\n');
            }
        }
    }
    out
}
pub fn merge(source: &str, extra: &str) -> Result<String, String> {
    if extra.is_empty() {
        return Ok(source.to_owned());
    }
    let mut result = source.to_owned();
    if !result.is_empty() && !result.ends_with('\n') {
        result.push('\n');
    }
    result.push_str(extra);
    if result.len() > package::MAX_SCRIPT {
        return Err("Combined script exceeds 256 KiB".into());
    }
    let mut seen = HashSet::new();
    for (id, _) in parts(&result).skip(1) {
        if !seen.insert(id) {
            return Err(format!("Duplicate behavior for #{id}"));
        }
    }
    if seen.len() > 64 {
        return Err("Limit of 64 object behaviors".into());
    }
    Ok(result)
}

#[derive(Default)]
pub struct Removed(Vec<(usize, String)>);
pub fn transition(source: &str, from: &Scene, to: &Scene, restore: &Removed) -> (String, Removed) {
    let mut kept = Vec::new();
    let mut removed = Removed::default();
    for (index, (id, part)) in parts(source).enumerate() {
        if id != 0 && from.get(id).is_ok() && to.get(id).is_err() {
            removed.0.push((index, part.to_owned()));
        } else {
            kept.push(part);
        }
    }
    for (i, text) in &restore.0 {
        kept.insert((*i).min(kept.len()), text);
    }
    let mut result = String::new();
    for part in kept {
        if !result.is_empty() && !result.ends_with('\n') {
            result.push('\n');
        }
        result.push_str(part);
    }
    (result, removed)
}

impl Workspace {
    pub fn set_code(&mut self, code: String) {
        if code != self.source {
            self.source = code;
            self.revision += 1;
            self.jump_to = None;
            self.problem.clear();
            self.breakpoints.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn copy_and_undo_keep_unrelated_edits() {
        let mut s = Scene::default();
        let root = s.insert(0, "Group").unwrap();
        let child = s.insert(root, "Cube").unwrap();
        let before = s.clone();
        let (_, map) = s.duplicate_with_ids(root).unwrap();
        let src = "// global\n// @node 2\nlet v=3;\n// @node 1\nlet y=5;";
        let copied = remap(src, &map);
        assert_eq!(copied, "// @node 4\nlet v=3;\n// @node 3\nlet y=5;\n");
        let combined = merge(src, &copied).unwrap().replace("global", "edited");
        let (undo, redo) = transition(&combined, &s, &before, &Removed::default());
        assert!(!undo.contains("@node 4"));
        assert!(undo.contains("edited"));
        assert_eq!(transition(&undo, &before, &s, &redo).0, combined);
        assert_eq!(map[&child], 4);
    }
    #[test]
    fn marker_matches_entire_id() {
        assert_eq!(marker("// @node 12"), Some(12));
        assert_eq!(marker("// @node 1x"), None);
        assert!(merge("// @node 12\n", "// @node 12\n").is_err());
    }
}
