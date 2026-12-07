# 007: Create commands facade and extract Workspaces domain

- **Parent PRD:** `issues/prd.md`
- **Type:** AFK
- **Blocked by:** `issues/002-pin-backend-ipc-command-contracts.md`

## What to build

Begin the deep-module refactoring of the monolithic backend commands layer (`E3`, `N3`) with zero behavior change. Convert the single commands file into a directory module whose facade (`mod`) re-exports every `#[tauri::command]` so `lib.rs` and all 44 frontend IPC contracts stay untouched. Extract the first cohesive deep domain module — **Workspaces** (workspaces CRUD, tasks CRUD, environment variables CRUD, and the shared manual drag-reordering helper, along with their inline unit tests) — leaving all remaining commands compiling and passing inside the facade until their domain slices land.

See `issues/prd.md` (Phase 3 — Backend Deep-Module Extraction, Interim States) and `docs/expectations.md` (`E3`, `N3`).

## Acceptance criteria

- [x] `src-tauri/src/commands.rs` is converted to `src-tauri/src/commands/mod.rs` with zero changes required to any IPC command name, parameter shape, or JSON output
- [x] `src-tauri/src/commands/workspaces.rs` owns workspaces CRUD (`get_workspaces`, `create_workspace`, `update_workspace`, `delete_workspace`), tasks CRUD (`get_tasks`, `create_task`, `update_task_status`, `delete_task`), env vars CRUD (`get_env_vars`, `set_env_var`, `delete_env_var`), manual reordering (`apply_manual_order`, `reorder_workspaces`, `reorder_resources`, `reorder_scripts`), and their inline unit tests
- [x] `commands/mod.rs` re-exports all moved commands cleanly so `lib.rs` compiles without changing `invoke_handler!`
- [x] All characterization tests (`001`, `002`) pass unmodified, and `cargo test --lib` + `cargo clippy --lib --all-targets -- -D warnings` pass cleanly on Windows and macOS
- [x] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(007)` in the code wherever it lives in code

## Compromises allowed

- [module] `src-tauri/src/commands/mod.rs` temporarily acts as a dual-resident facade holding both re-exports of extracted modules and the remaining unmoved legacy commands until all six domain modules are extracted → resolved in `issues/011-extract-timers-backup-settings-and-finish-commands-split.md`

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(007)` comment, where 007 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## User stories addressed

- User story 3: As the React frontend, I want all 44 Tauri IPC command names, request shapes, and `camelCase` JSON response structures to remain unchanged while the Rust backend is reorganized, so that no UI action breaks (`E3`).
- User story 11: As a maintainer new to Rust and Tauri, I want the monolithic backend command file split into a small set of deep, domain-aligned modules behind a single re-exporting facade, so that each area is easy to read, reason about, and test without chasing logic across dozens of shallow files (`N3`).
