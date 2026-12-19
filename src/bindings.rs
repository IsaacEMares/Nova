//! Local play controls. Configuration is portable and never written on startup.
use crate::package::{invalid, read_bounded, replace_file};
use eframe::egui::{self, Key};
use std::{io, path::Path};

const DEFAULT: [Key; 5] = [Key::W, Key::A, Key::S, Key::D, Key::Space];
const ACTIONS: [&str; 5] = ["Forward", "Left", "Back", "Right", "Jump"];
const FILE: &str = "Nova.keys";

/// Exclude the camera, editor and playback shortcuts, including P and R.
fn allowed(k: Key) -> bool {
    let name = k.name().as_bytes();
    !matches!(k, Key::P | Key::R)
        && (matches!(k, Key::Space | Key::Enter)
            || (name.len() == 1 && name[0].is_ascii_alphanumeric()))
}

fn parse(source: &str) -> Option<[Key; 5]> {
    let mut tokens = source.split_ascii_whitespace();
    if tokens.next()? != "nova-keys-v1" {
        return None;
    }
    let mut keys = DEFAULT;
    for i in 0..keys.len() {
        let key = Key::from_name(tokens.next()?)?;
        if !allowed(key) || keys[..i].contains(&key) {
            return None;
        }
        keys[i] = key;
    }
    tokens.next().is_none().then_some(keys)
}

fn read(path: &Path) -> io::Result<[Key; 5]> {
    let data = read_bounded(path, 256)?;
    std::str::from_utf8(&data)
        .ok()
        .and_then(parse)
        .ok_or_else(|| invalid("Unsupported or invalid key bindings"))
}

pub struct Bindings {
    active: [Key; 5],
    draft: [Key; 5],
    message: String,
}

impl Default for Bindings {
    fn default() -> Self {
        let config = std::env::current_exe().map(|exe| exe.with_file_name(FILE));
        let (active, message) = match config.and_then(|path| read(&path)) {
            Ok(keys) => (keys, String::new()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (DEFAULT, String::new()),
            Err(_) => (DEFAULT, "Could not load Nova.keys. Using defaults.".into()),
        };
        Self {
            active,
            draft: active,
            message,
        }
    }
}

impl Bindings {
    pub fn keys(&self) -> [Key; 5] {
        self.active
    }

    pub fn hint(&self) -> String {
        let names = self.active.map(Key::name);
        let sep = if names[..4].iter().all(|n| n.len() == 1) {
            ""
        } else {
            " "
        };
        format!("{}   Move   •   {}   Jump", names[..4].join(sep), names[4])
    }

    fn choose(&mut self, index: usize, key: Key) {
        if !allowed(key) {
            return;
        }
        self.message.clear();
        if let Some(other) = self.draft.iter().position(|&k| k == key) {
            self.draft.swap(index, other);
        } else {
            self.draft[index] = key;
        }
    }

    fn apply(&mut self, path: &Path) -> io::Result<()> {
        let text = format!("nova-keys-v1 {}\n", self.draft.map(Key::name).join(" "));
        if parse(&text) != Some(self.draft) {
            return Err(invalid("Choose a separate key for each action."));
        }
        replace_file(path, text.as_bytes())?;
        self.active = self.draft;
        Ok(())
    }

    pub fn show(&mut self, ui: &mut egui::Ui) {
        ui.label("Choosing an assigned key swaps the two controls.");
        ui.add_space(4.);
        egui::Grid::new("nova-controls")
            .num_columns(2)
            .spacing([22., 6.])
            .show(ui, |ui| {
                for (i, action) in ACTIONS.iter().enumerate() {
                    ui.label(*action);
                    egui::ComboBox::from_id_salt(("binding", i))
                        .width(138.)
                        .selected_text(self.draft[i].name())
                        .show_ui(ui, |ui| {
                            for &key in Key::ALL {
                                if !allowed(key) {
                                    continue;
                                }
                                let choice = match self.draft.iter().position(|&k| k == key) {
                                    Some(j) if j != i => {
                                        format!("{}    ·    {}", key.name(), ACTIONS[j])
                                    }
                                    _ => key.name().into(),
                                };
                                if ui.selectable_label(self.draft[i] == key, choice).clicked() {
                                    self.choose(i, key);
                                }
                            }
                        });
                    ui.end_row();
                }
            });
        ui.add_space(4.);
        ui.horizontal_wrapped(|ui| {
            if ui.button("Apply").clicked() {
                self.message = match std::env::current_exe()
                    .and_then(|exe| self.apply(&exe.with_file_name(FILE)))
                {
                    Ok(()) => "Controls saved beside this app in Nova.keys.".into(),
                    Err(e) => format!("Could not save controls. {e}"),
                };
            }
            if ui.button("Revert").clicked() {
                self.draft = self.active;
                self.message.clear();
            }
            if ui.button("Defaults").clicked() {
                self.draft = DEFAULT;
                self.message.clear();
            }
        });
        if !self.message.is_empty() {
            ui.label(&self.message);
        } else if self.active != self.draft {
            ui.label("Press Apply to save these controls.");
        } else {
            ui.label("Arrows look around. P pauses and R restarts.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fresh() -> Bindings {
        Bindings {
            active: DEFAULT,
            draft: DEFAULT,
            message: String::new(),
        }
    }

    #[test]
    fn reserved_keys_and_duplicates_are_rejected() {
        for key in [
            Key::ArrowLeft,
            Key::ArrowUp,
            Key::ArrowRight,
            Key::ArrowDown,
            Key::F3,
            Key::F5,
            Key::Escape,
            Key::P,
            Key::R,
        ] {
            assert!(!allowed(key));
            assert!(parse(&format!("nova-keys-v1 W A S D {}", key.name())).is_none());
        }
        assert!(parse("nova-keys-v1 W W S D Space").is_none());
        assert!(parse("nova-keys-v1 W A S D").is_none());
        assert!(parse("nova-keys-v1 W A S D Space A").is_none());
    }

    #[test]
    fn assignments_swap_and_only_persist_when_applied() {
        let mut b = fresh();
        let path = std::env::temp_dir().join(format!(
            "nova-keys-{}-{}.test",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        b.choose(0, Key::D);
        b.choose(4, Key::Num1);
        assert_eq!(b.keys(), DEFAULT);
        b.apply(&path).unwrap();
        assert_eq!(
            read(&path).unwrap(),
            [Key::D, Key::A, Key::S, Key::W, Key::Num1]
        );
        assert_eq!(b.hint(), "DASW   Move   •   1   Jump");
        b.draft = DEFAULT;
        b.apply(&path).unwrap();
        assert_eq!(read(&path).unwrap(), DEFAULT);
        std::fs::remove_file(path).unwrap();
    }
}
