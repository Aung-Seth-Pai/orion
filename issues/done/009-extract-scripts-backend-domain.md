# 009: Extract Scripts backend domain

- **Parent PRD:** `issues/prd.md`
- **Type:** AFK
- **Blocked by:** `issues/007-extract-commands-facade-and-workspaces-domain.md`

## What to build

Extract the **Scripts** domain from the commands facade into a cohesive deep module (`src-tauri/src/commands/scripts.rs`) with zero behavior change. Keep automation scripts CRUD, validation, temporary file lifecycle, interpreter invocation, workspace env-var/WSLENV injection, timeout handling, and 64 KB output capping together in one self-contained module along with their inline unit tests, re-exported transparently through `commands/mod.rs`.

See `issues/prd.md` (Phase 3 — Backend Deep-Module Extraction) and `docs/expectations.md` (`E3`, `N3`).

## Acceptance criteria

- [x] `src-tauri/src/commands/scripts.rs` owns `get_scripts`, `create_script`, `update_script`, `delete_script`, `execute_script`, `run_temp_script`, `append_capped`, script validation helpers, and their inline unit tests
- [x] `commands/mod.rs` re-exports all extracted commands with unchanged IPC signatures and JSON contracts
- [x] All characterization tests (`001`, `002`) pass unmodified, and `cargo test --lib` + `cargo clippy --lib --all-targets -- -D warnings` pass cleanly on Windows and macOS
- [x] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(009)` in the code wherever it lives in code

## Compromises allowed

None planned.

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(009)` comment, where 009 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## User stories addressed

- User story 3: As the React frontend, I want all 44 Tauri IPC command names, request shapes, and `camelCase` JSON response structures to remain unchanged while the Rust backend is reorganized, so that no UI action breaks (`E3`).
- User story 11: As a maintainer new to Rust and Tauri, I want the monolithic backend command file split into a small set of deep, domain-aligned modules behind a single re-exporting facade, so that each area is easy to read, reason about, and test without chasing logic across dozens of shallow files (`N3`).
