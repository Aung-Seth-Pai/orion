# 011: Extract Timers and Backup/Settings domains and finish commands split

- **Parent PRD:** `issues/prd.md`
- **Type:** AFK
- **Blocked by:**
  - `issues/008-extract-resources-backend-domain.md`
  - `issues/009-extract-scripts-backend-domain.md`
  - `issues/010-extract-search-and-ai-backend-domain.md`

## What to build

Complete the backend deep-module refactor (`E3`, `N3`) by extracting the final two cohesive domains — **Timers** (`src-tauri/src/commands/timers.rs`) and **Backup & Settings** (`src-tauri/src/commands/backup.rs`) — along with their inline unit tests, and slimming `src-tauri/src/commands/mod.rs` down to a clean facade containing only shared DB lock/utility helpers, tiny platform/log commands, and re-exports. Remove the dual-resident compromise introduced in `007`.

See `issues/prd.md` (Phase 3 — Backend Deep-Module Extraction, Interim States) and `docs/expectations.md` (`E3`, `N3`).

## Acceptance criteria

- [x] `src-tauri/src/commands/timers.rs` owns `log_timer_session`, `get_workspace_time`, `get_all_workspace_times`, `reset_workspace_time`, `notify_timer_complete`, notification icon lookup, and their inline unit tests
- [x] `src-tauri/src/commands/backup.rs` owns `export_all_data` (and any Rust backup-save command added in `005`), `inspect_backup`, `import_data`, `unseal_backup`, orphan pruning, import summary, `get_settings`, `update_setting`, `set_spotlight_shortcut`, `stored_spotlight_shortcut`, `toggle_autostart`, and their inline unit tests
- [x] `src-tauri/src/commands/mod.rs` contains no remaining legacy domain handlers (only shared helpers, `get_platform_info`, `open_log_folder`, and `pub use` re-exports), and every domain module aligns with `N3`
- [x] All characterization tests (`001`, `002`) pass unmodified, and `cargo test --lib` + `cargo clippy --lib --all-targets -- -D warnings` pass cleanly on Windows and macOS
- [x] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(011)` in the code wherever it lives in code

## Compromises allowed

None planned.

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(011)` comment, where 011 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## Compromises to resolve

- [x] [module] Dual-resident `commands/mod.rs` holding both re-exports and unmoved legacy commands → thin facade delegating to six deep domain modules (from `issues/007-extract-commands-facade-and-workspaces-domain.md`)

Before starting, check `issues/compromises.md` for open entries owned by this issue, including any added while earlier issues were implemented, and search the code for their `COMPROMISE(` markers. This issue isn't done until each one is resolved: replaced with the intended design, or kept by an explicit user decision. Then its markers are removed and its register entry is updated.

## User stories addressed

- User story 3: As the React frontend, I want all 44 Tauri IPC command names, request shapes, and `camelCase` JSON response structures to remain unchanged while the Rust backend is reorganized, so that no UI action breaks (`E3`).
- User story 11: As a maintainer new to Rust and Tauri, I want the monolithic backend command file split into a small set of deep, domain-aligned modules behind a single re-exporting facade, so that each area is easy to read, reason about, and test without chasing logic across dozens of shallow files (`N3`).
