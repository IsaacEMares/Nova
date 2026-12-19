use scene_lab::{Result, Scene};
use std::io::{self, BufRead, Write};
const HELP: &str = "tree                 show hierarchy and world positions
add PARENT NAME      create a child (0 for root)
pos ID X Y Z         set local position
vel ID X Y Z         set local speed in units per second
parent ID PARENT     move in hierarchy, keeping local coordinates
remove ID            remove a leaf
play TICKS           preview 1 to 3600 ticks from start at 60 Hz
save NAME            write a new NAME.scene in this folder
load NAME            open NAME.scene and replace current edits
new / demo           reset to empty scene or harbor
help / quit          show commands or exit";
fn demo() -> Scene {
    Scene::decode(include_str!("../harbor.scene")).unwrap()
}
fn show(s: &Scene, ticks: u32) -> Result<()> {
    let mut r = s.bake()?;
    for _ in 0..ticks {
        r.tick()
    }
    println!("\n  ID  Scene                         World XYZ");
    for (id, d, p) in r.rows() {
        let n = s.get(id)?;
        let label = format!("{}{}", "  ".repeat(d.min(24)), n.name);
        println!(
            "{id:>4}  {label:<28}  {:>7.2} {:>7.2} {:>7.2}",
            p[0], p[1], p[2]
        );
    }
    if ticks > 0 {
        println!(
            "Preview at {:.2}s | returned to edit mode",
            ticks as f32 / 60.
        );
    }
    Ok(())
}
fn num<T: std::str::FromStr>(s: &str) -> Result<T> {
    s.parse().map_err(|_| format!("Invalid number {s}"))
}
fn run(s: &mut Scene, line: &str) -> Result<()> {
    let w: Vec<_> = line.split_whitespace().collect();
    match w.as_slice() {
        [] => return Ok(()),
        ["help"] => {
            println!("{HELP}");
            return Ok(());
        }
        ["tree"] => {}
        ["add", p, n @ ..] => {
            s.insert(num(p)?, &n.join(" "))?;
        }
        ["parent", id, p] => s.reparent(num(id)?, num(p)?)?,
        ["remove", id] => s.remove_leaf(num(id)?)?,
        ["pos" | "vel", id, x, y, z] => {
            s.set(num(id)?, w[0] == "vel", [num(x)?, num(y)?, num(z)?])?
        }
        ["play", t] => {
            let ticks = num(t)?;
            if !(1..=3600).contains(&ticks) {
                return Err("Choose 1 to 3600 ticks".into());
            }
            return show(s, ticks);
        }
        ["demo"] => *s = demo(),
        ["new"] => *s = Scene::default(),
        ["save" | "load", name]
            if name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') =>
        {
            let path = format!("{name}.scene");
            if w[0] == "save" {
                let mut f = std::fs::File::create_new(&path).map_err(|e| e.to_string())?;
                f.write_all(s.encode().as_bytes())
                    .map_err(|e| e.to_string())?;
                println!("Saved {path}");
                return Ok(());
            } else {
                *s = Scene::decode(&std::fs::read_to_string(path).map_err(|e| e.to_string())?)?
            }
        }
        _ => return Err("Check command and arguments with help".into()),
    }
    show(s, 0)
}
fn main() {
    let mut s = demo();
    println!("NOVA   /   0.2   /   Rust engine\nTry play 120, then tree. Type help for commands.\nSave before reset or exit. Folder: {}",std::env::current_dir().unwrap().display());
    show(&s, 0).unwrap();
    let mut lines = io::stdin().lock().lines();
    loop {
        print!("\nscene > ");
        if io::stdout().flush().is_err() {
            break;
        }
        let Some(Ok(line)) = lines.next() else { break };
        if line.trim() == "quit" {
            break;
        }
        if let Err(e) = run(&mut s, &line) {
            println!("Error: {e}")
        }
    }
}
