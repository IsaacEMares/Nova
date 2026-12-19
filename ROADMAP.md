# Nova roadmap

**0.4 scripting passed its acceptance checks in Nova 0.4.2.** The next milestone is 0.5, textures and advanced materials. The editor workflow repairs in 0.4.0 covered script layout, placement and drag-and-drop. They were tracked separately from the scripting requirements.

| Milestone | Scope |
|---|---|
| 0.1–0.3 | Editor, playable scenes, project folders and assets |
| 0.4 | Gameplay scripting, object behavior, events, collision callbacks, runtime spawning and removal, code completion and debugging |
| 0.5 | Textures and advanced materials |
| 0.6 | Physics and collision overhaul |
| 0.7 | Lighting and graphics |
| 0.8 | Animation, sound and particles |
| 0.9 | Profiling, optimization and controlled comparisons |
| 1.0 | Stability, packaging, plane handles, multi-select and hierarchy indentation in search |

## Language decision

Keep Rhai for this milestone. It already supports live editing, scripts packaged with games and bounded evaluation. Keep engine APIs in Rust. Revisit a custom language after profiling real games and identifying specific authoring problems.

## Scripting acceptance checks

The 0.4.2 release passed 65 editor tests and 17 core integration tests. The Windows editor checks used temporary projects and the packaged executable.

| Workflow | Verified result |
|---|---|
| Object scripts and gameplay | Switchyard uses separate switch and gate behaviors. Walking through the switch and pressing E records one visit, removes the barrier and allows the player to win. Runtime changes disappear on Stop. |
| Script debugging | Clicking line 5 in Sky Relay and choosing Debug stops at that line. F10, F5 and Esc step, continue and exit. Variables remain in scope. |
| Editing and reuse | Duplicating a scripted object, deleting it, undoing and redoing preserve unrelated edits. Two copies run after saving and reopening. Prefab insertion remaps the owner and undo removes the inserted behavior. |
| Failure and recovery | A broken object script reports its document line. After correction the scene runs. A separate test verifies that a failed live reload leaves the paused world intact. |
| Distribution | Switchyard was completed in editor Play, exported and launched as a standalone Windows game. |

To repeat the Windows checks, build the release editor, then run `tests/windows/Smoke.ps1` with the same Rust toolchain. The test program injects input into a separate copy and leaves its captures and projects in the temporary folder it prints. Use a 1360 × 820 editor window at default UI scaling for the pointer checks.

## First 0.5 task

Start with a material test scene. Use identical meshes under fixed lighting to compare the existing color texture, roughness and metalness controls against a material with a normal map and per-pixel roughness. Check that old scenes retain their look, shared textures survive save and reload, and the standalone export matches the editor.
