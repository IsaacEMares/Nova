# Nova 0.4.2  •  Windows x64

Nova is a Rust 3D game engine and Windows editor. Build scenes, write gameplay in Rhai, debug scripts in the editor and export standalone games. The renderer uses wgpu and the editor uses egui.

**[Roadmap](ROADMAP.md)** · [Build from source](#build-from-source) · [Windows packaging](installer/README.md) · [Sample projects](Projects/)

![Nova 0.4.2 editing Beacon Harbor with the hierarchy, viewport and inspector open](docs/editor.png)

## Where to start

The 0.4 scripting milestone passed its acceptance checks. The [first 0.5 task](ROADMAP.md#first-05-task) is a test scene for normal maps and per-pixel roughness. For that work, start with [scene data](src/lib.rs), the [renderer](src/renderer.rs) and the [WGSL shader](src/scene.wgsl). The [roadmap](ROADMAP.md) covers milestones through 1.0.

For gameplay examples, see [Switchyard's gate script](Projects/Switchyard/Scripts/Gate%20Run.rhai) and [Prism Run](Projects/Prism%20Run/README.md). Copy the sample project folders into a `Projects` directory beside the compiled editor to open them in Nova.

## Run the editor

After building from source or installing Nova, open the editor. It starts on Beacon Harbor. Press **F5** to play, then **Esc** to return to the editor. The compiled app and exported games run without a Rust installation. Use a writable folder and a graphics driver with Vulkan or DirectX 12 support. If startup fails, check for a .log file beside the executable.

## Debugging a script

1. Open **Script**, enable **Use script** and click a line number beside an executable statement. A red dot marks the breakpoint.
2. Click **Debug**. With no breakpoints set, Nova pauses at the first executable statement. With breakpoints set, it waits until the script reaches one. Comments, empty lines and function headings may never trigger a stop.
3. The paused view highlights the current line and shows the owner and variables in scope. **F10** advances to the next executable line, including inside called functions. **F5** continues. **Esc** ends the run. While paused you can click a row to toggle its breakpoint. Arrays and maps show their type.
4. Return to the editor to change the code. Breakpoints are temporary and clear on reload, changes in line count and scene actions that replace script text. Ordinary Play and exported games run without the debug worker.

To try the debugger on Sky Relay, launch `Nova.exe --relay --debug-line 5` from the Nova folder. The script pauses inside `on_start()` with `powered` visible in Variables.

## Object scripting

Select an object in the hierarchy and open **Script → Attach selected**. Nova adds a block starting with `// @node 12` using the actual node ID. Everything before the first marker belongs to the scene. Each block has its own globals, on_start() and update(). Use **Find behavior** to return to an attachment. Remove the entire block to detach. Keep the marker with its code. Deleting a node removes its block and those of its children. Undo restores them.

**Duplicate** and **Save as prefab** carry attached behaviors for the entire branch. Each copy gets fresh node IDs and its own script variables. Use `@self` for the object that owns a behavior. Names and numeric IDs inside code stay literal. Scene-level code and scripts from other branches stay in the source scene. In a scene using classic rules, turn on **Use script** to run the imported behaviors. Older prefabs still load with their original contents.

- Use `rotate("@self", 0, 45 * dt(), 0)` in update() to spin the owner. Other object names work across blocks.
- Define on_enter(), on_exit() or on_interact() for player contact. The last callback runs on an E press during contact. These events use the world bounding box, including for non-solid triggers.
- Try `create_object("Cube", "Box", 2, 1, 0)` and `destroy("Box")`. Both operate on the play copy. Destroy includes descendants. Structural changes rebuild scene indices, so use them occasionally. Each tick allows eight changes.
- Type the first two letters of a function and click a suggestion. During scripted play choose **Edit script → Inspect variables** to view globals in Output. For object errors, use the **Document line** number to find the statement. The Rhai diagnostic also gives the line within the block.
- Each scene supports up to 64 object blocks. Scripts remain in the same project .rhai file and travel with scripted exports.

## Editor workflows in 0.4

- **Script** keeps the hierarchy and inspector in view. Select a node to check its name and properties while writing code. The resizable **Output** panel below the script keeps the last 100 check results, runtime errors and reload or export diagnostics for the scene. Use **Clear** to empty it. Script edits use the text editor's undo history. The top **Undo scene** and **Redo scene** buttons affect objects.
- **+ Add** inserts a child of the selected node at the center of the camera view. For a specific point, right-click a surface and choose an object under **Add here**. Empty space uses the camera pivot depth. Select **Scene root** first if you want a top-level object.
- **Drag a hierarchy row** onto a new parent, or onto **Scene root** to detach it. Nova rejects cycles. Dragging keeps the object in world space. Rotated parents with unequal scales can require shear, which Nova approximates using rotation and scale. The status bar reports this. Ctrl+Z undoes the move.
- **Assets** opens a resizable shelf under the 3D view. Drop files onto the shelf to import them. Drag a GLB model or prefab into the viewport to place it under the selected parent. Drag an image or built-in material onto a mesh to paint it. Clicking a material still applies it to the selection.

## Try a first change

1. Choose **+ Template → Sky Relay → Open scene**. Press **F5** and walk toward the orange cube. Press **E** nearby, then step onto the green pad.
2. Stop with **Esc**. Open **Script** and find the line that calls `rotate("Cube", 0, 80 * dt(), 0)`. Change 80 to 180, click **Check**, then play again. The cube now turns half a revolution per second.
3. Choose **Edit script** during play to experiment. **Apply and resume** keeps the play world, resets script variables and runs startup again. **Keep running old code** continues with the prior script. Save your edits after stopping.
4. Choose **Projects → + New project**. Enter a project name and a first scene name to save the scene and its script together. Use **Ctrl+O** to open that project next time.
5. Choose **Export game** to build a standalone Windows game. Use **File → Show exports folder** to find it. Each export gets its own file containing the active scene, embedded assets and active rules. You can move the .exe to another folder by itself. Enabled scripts are readable in the game file. Disabled drafts stay in the project.

## Explore the templates

| Template | What to try |
|---|---|
| Beacon Harbor | Collect five crystals, then reach the lighthouse pad. Jump onto the crate for the elevated crystal. Falling in water returns you to the start. |
| Sky Relay | Change the interactive cube, target, messages or score in Script. |
| Physics lab | Watch 18 dynamic boxes fall. Walk into the stack or add a RigidBody. |
| Windmill Ridge | Follow the crystals over generated hills. Use **+ Add → Terrain** in a blank scene to make a new landscape. |
| Blank | Start with a floor and a spawn. Add obstacles and goals or write your own rules. |

## Controls

| In play | Input |
|---|---|
| Walk relative to camera / jump | W A S D / Space |
| Look around / zoom | Drag or arrow keys / wheel |
| Pause or resume / restart | P / R |
| Stop preview or exit standalone game | Esc |
| Toggle sound | Mute or Unmute |
| Frame rate and timing overlay | F3 |

**File → Movement keys** changes the local movement controls. Nova keeps settings in Nova.keys beside the executable. When moving a standalone game to an empty folder it starts with default controls.

| In the editor | Input |
|---|---|
| Select | Click an object or hierarchy entry |
| Orbit / pan / zoom | Drag / Shift + drag / wheel |
| Frame selection / reset camera | F / Home |
| Move / rotate / scale | W / E / R, then drag a colored axis |
| Snap | Toggle Snap or hold Ctrl while dragging |
| Duplicate / delete selection and children | Ctrl+D / Delete |
| Undo / redo scene edits | Ctrl+Z / Ctrl+Y |
| Save / open | Ctrl+S / Ctrl+O |
| Play / performance overlay | F5 / F3 |

## Build a level

- **Layout.** Y points up. A unit cube centered at Y = 0.5 rests on the floor. Use the inspector for local coordinates, scale, rotation, parenting and velocity. Keep a solid surface below Spawn. The Parent menu in the inspector keeps local values, so the object may move in the world. Drag a row in the hierarchy to keep its world position.
- **Rules.** With **Use script** off, add Pickup crystals and a Goal pad. Without a goal, collecting the last crystal wins. Without objectives you can explore freely. Pressing Play creates a separate simulation, so you can stop without moving objects in your authored level.
- **Art.** Drop a static .glb into the scene to add geometry. Press F to frame the selection. Drop a PNG or JPG onto a mesh in the scene to texture it, or drop files in **Assets** to keep copies for reuse. Adjust color, tiling, roughness and metalness. Use **Lighting** for sun, ambient light and fog. Add PointLight nodes for up to eight local lights.
- **Reuse.** Select an object or group and choose **Save as prefab**. Insert copies from **Assets**. Each instance can be edited independently.
- **Motion.** Try **+ Add → Effects** for Sparkles, Fire, Fountain, Spinner and Bobbing. RigidBody boxes support gravity, pushing and stacking. Contact uses axis-aligned bounds, so rotated and curved shapes can collide beyond their visible surfaces. The box solver has no angular dynamics.
- **Rendering.** The **Render** menu changes 3D resolution while keeping the interface sharp. Try **Balanced 80%** or **Fast 65%** if performance drops in a complex scene.

## Reading the F3 overlay

The graph shows up to 120 recent frame intervals, with the newest on the right. The horizontal line marks 16.7 ms, the budget for 60 fps. Look for spikes when moving around your level. P95 is the time that 95% of sampled intervals stay at or below. Max is the longest interval. A large gap between the average and Max can reveal a brief hitch. Sampling pauses while the game is paused or you edit code.

CPU update covers game logic and physics. CPU batching prepares the scene for drawing. CPU submit records and submits graphics work. Frame intervals include waiting for display refresh and other work. These numbers do not measure GPU execution time. Compare like scenes, resolutions and hardware before drawing conclusions about performance.

## Scripting

Nova uses Rust for the engine and Rhai for gameplay. You can edit the rules without rebuilding Rust. Enable **Use script** to activate the scene script in Play and exports. **Check** tries startup and the first update on a temporary copy. Open **API reference** for available calls. Script execution has a 20,000-operation budget per invocation.

Global statements run at startup. The optional on_start() runs once and update() runs 60 times per simulated second. Names are case sensitive. With duplicate names the lowest node ID wins. Transforms are local, angles use degrees and dt() returns seconds. Here is a complete script for a level with a node named Cube.

```rhai
fn on_start() {
    message("Walk up to the cube");
    target("Cube");
}

fn update() {
    rotate("Cube", 0, 90 * dt(), 0);
    if near("Cube", 2.5) && pressed("e") {
        color("Cube", 0.1, 1.0, 0.5);
        add_score(100);
        win("Switch activated!");
    }
}
```

## Saving and recovery

The installed editor stores files under `%LOCALAPPDATA%\Programs\Nova`. The portable build uses its own folder. **Projects → Show folder** opens the selected location. Local scenes use the editor directory directly. Named projects use `Projects\<project>`. Copy the entire project folder when backing up your work.

| Folder | Contents |
|---|---|
| Scenes | .scene files with geometry and applied images |
| Scripts | .rhai code and .mode files for each scene |
| Assets | Reusable source files |
| Prefabs | Saved object groups |
| Backups | Prior versions created by overwriting a scene |

**File → Scene history** opens a previous revision as an unsaved copy. Save it under a different name to keep both versions. **Reload file** replaces the script editor text from the saved .rhai file. Save any changes you want to keep first.

## Import and export limits

- GLB import supports uncompressed static triangles, normals and constant material factors. Source textures, skinning and animation are unsupported. Use embedded data up to 32 MiB, 4 MiB of JSON and 200,000 expanded vertices.
- PNG and JPEG files can be up to 16 MiB. Nova resizes maps to 256 × 256, uses box projection and supports up to 24 distinct images per scene.
- Scenes have a 32 MiB size limit and a 250,000-node limit. Scripts can be up to 256 KiB. These limits do not predict how quickly a scene will run.

## Build from source

From the extracted source folder with Rust and a native linker installed, run the following commands.

    cargo test --release --locked
    cargo run --release --locked --bin studio
    cargo build --release --locked --bin studio

Build.ps1 also supports the original workspace's local Rust and MinGW tools. The compiled editor is release\studio.exe in the Cargo target folder. The packaged Windows version includes a Nova icon and version resources. The internal scene_lab crate name and harbor.scene fixture remain for compatibility with the original command-line demo.

| Area | Files under src |
|---|---|
| Scene data and rendering | lib.rs, renderer.rs, scene.wgsl, mesh.rs, camera.rs, lighting.rs |
| Editor | studio.rs, panels.rs, viewport.rs, placement.rs, workspace.rs, code.rs, bindings.rs |
| Content | assets.rs, import.rs, prefab.rs, templates.rs, terrain.rs, effects.rs, world.rs |
| Play and persistence | game.rs, script.rs, behavior.rs, debug.rs, project.rs, package.rs |

For an automated preview run `Nova.exe --snapshot preview.png`. Add --relay, --physics or --ridge to select a template, --play to preview gameplay, or --stats to open the F3 overlay. Use --export-demo to build the selected sample. Exported games also accept --snapshot.

