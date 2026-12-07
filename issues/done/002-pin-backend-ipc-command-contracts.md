# 002: Pin backend IPC command contracts

- **Parent PRD:** `issues/prd.md`
- **Type:** AFK
- **Blocked by:** `issues/001-pin-backend-db-backup-platform-contracts.md`

## What to build

Build the backend command characterization safety net (`E3`) that records the current observable behavior and `camelCase` JSON contract of Orion's command domains (workspaces, resources, scripts, search, timers, tasks, env vars, settings, and backup export/import) against an in-memory SQLite database. These tests must interact through stable boundary interfaces rather than private internal helpers so they continue passing untouched while the monolithic commands file is later split into six deep domain modules.

See `issues/prd.md` (Phase 1 — Characterization Safety Net, Testing Decisions) and `docs/expectations.md` (`E3`).

## Acceptance criteria

- [x] `src-tauri/tests/commands_contract.rs` pins `E3` across all command domains: workspace CRUD/reorder, resource CRUD/validation/path normalization/suggestions, script CRUD/validation, scoped keyword search, timer logging/totals/reset, task CRUD/toggling, env var upsert/validation/delete, settings read/write, and atomic backup export/import
- [x] Serialized JSON payload shapes (`camelCase` field names and required/optional fields) are explicitly asserted so refactoring cannot drift from the TypeScript frontend contract
- [x] Tests use fresh deterministic in-memory SQLite databases via the test connection seam from `001` and do not depend on OS files or network access
- [x] All tests pass on today's unmodified production behavior, and `cargo clippy --lib --all-targets -- -D warnings` stays clean
- [x] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(002)` in the code wherever it lives in code

## Compromises allowed

None planned.

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(002)` comment, where 002 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## User stories addressed

- User story 3: As the React frontend, I want all 44 Tauri IPC command names, request shapes, and `camelCase` JSON response structures to remain unchanged while the Rust backend is reorganized, so that no UI action breaks (`E3`).
