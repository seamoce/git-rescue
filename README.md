# Git Rescue

Practice Git recovery in an offline game. Every command acts on a simulated repository. The game does not run Git, open local repositories, or send data to an AI service.

![Git Rescue’s Merge Conflict Triage mission: the commit graph, highlighted conflict diff, terminal output, and a hint](docs/images/git-rescue.png)

## Play on macOS

From the workspace root, run:

```sh
cargo run --locked --bin git-rescue
```

The app was tested on Apple Silicon with stable Rust 1.97.1 and Xcode. It compiles Metal shaders at launch. The optional Xcode Metal compiler is not required.

## Play in a browser

From the workspace root, run:

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
./scripts/build-web.sh
python3 -m http.server 8472 --bind 127.0.0.1 --directory web
```

Open <http://127.0.0.1:8472/>. The browser uses WebGPU when available and falls back to WebGL2. Add `?renderer=webgl2` to select WebGL2 directly. To serve the game from another host, publish the `web/` directory with the generated `web/pkg/` files and use HTTPS.

## How to play

1. Open `git status` in the terminal. Inspect the commit graph, file diffs, and rescue checklist.
2. Type a command and press **Enter**. Use **Tab** to complete it or **↑/↓** to recall a command.
3. Open **Commands** for the supported syntax. Select a file to edit, stage, unstage, or resolve it.
4. Ask the copilot for a **Nudge**, **Strategy**, or **Command**. **Insert into CLI** only fills the input. Review the command before you run it.
5. Use **Undo** or **Redo** to move between repository snapshots. **Reset** starts the mission again and clears its score penalties.

Press **?** (with an empty terminal input or while not typing) or click **? Help** for the keyboard reference. **Quick start** spotlights the mission brief, repository workspace, checklist, terminal, and hints. Use **← / →** to move through the tour and **Esc** to leave it.

- **Alt+H** opens Hints. Use **Tab** to pick a hint and **Enter** to request it. Opening the panel costs nothing.
- **Alt+M** opens Missions. Use **↑ / ↓** and **Enter** to switch, or **Tab** to reach **Unlock all missions**.
- **Alt+R** opens the reset confirmation. **Keep playing** is focused by default; use **Tab** to reach **Reset mission** or **Esc** to cancel. On Mac, **Alt** is **Option**.

On desktop, drag the divider above Goals to resize the terminal. Open **Hints** to show the copilot and drag its left edge to adjust its width. Double-click either divider to reset it.

Each rescue earns up to three stars. Failed or excess moves, lost work, Undo, and hints reduce the rating. Read-only inspection does not cost a move. Clear each mission to unlock the next one, or turn on **Unlock all** in **Missions**. Progress stays in memory for the current app session.

| Mission | Challenge |
|---|---|
| Secrets in Staging | Keep a fake API key out of history without deleting the local file. |
| Wrong Branch Commit | Move a commit to a feature branch without losing unstaged QA notes. |
| Merge Conflict Triage | Integrate two different auth rules and test the exact staged result. |
| Lost in the Reflog | Find and restore two commits after a hard reset. |

## Scope and development

This is the four-mission MVP. Diagnostics & Remotes is a planned track. Interactive rebase, stash, bisect, and remote commands are not implemented. The simulator supports a subset of Git. `test` checks mission fixtures; it does not compile or execute edited code.

- `crates/git-game-core/`: dependency-free Git engine, command parser, mission checks, copilot rules, and session history.
- `crates/git-rescue-ui/`: the same three GPUI panes on desktop and `gpui_web`.
- `web/`: the browser launcher and generated WebAssembly package.

```sh
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo fmt --all --check
```

See `crates/git-rescue-ui/assets/` for font licenses and the license of the GPUI input example. See `vendor/gpui-pre-macos/PATCH.md` for the stable Rust compatibility patch.
