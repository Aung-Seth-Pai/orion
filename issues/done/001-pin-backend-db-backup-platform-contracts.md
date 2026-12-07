# 001: Pin backend DB, backup, and platform contracts

- **Parent PRD:** `issues/prd.md`
- **Type:** AFK
- **Blocked by:** None, can start immediately

## What to build

Add the first backend characterization safety net covering Orion's database migrations (`E2`), encrypted and plaintext cross-platform backup format (`E1`), and platform capability rules (`E4`). Expose only the minimal crate-public test seams needed so Rust integration tests can exercise SQLite initialization (including `sqlite-vec` extension registration before `Connection::open`), backup unsealing/decryption against the existing encrypted fixture, and platform runnability/path rules without booting a Tauri window. Every test must pass on today's unmodified behavior before any production refactor or security fix runs.

See `issues/prd.md` (Phase 1 — Characterization Safety Net, Testing Decisions) and `docs/expectations.md` (`E1`, `E2`, `E4`).

## Acceptance criteria

- [x] `src-tauri/tests/backup_contract.rs` pins `E1`: verifies `orionBackup: "encrypted"` format version 1 decryption against the committed fixture, AES-256-GCM + Argon2id round-trip, wrong-password/tampered-header rejection before touching stored data, and plaintext v1/v2 backup acceptance
- [x] `src-tauri/tests/db_contract.rs` pins `E2`: verifies fresh and legacy (schema v0–v3) databases converge to `SCHEMA_VERSION` 3 with `sqlite-vec` registered and zero data loss across workspaces, resources, scripts, timers, tasks, env vars, and settings
- [x] `src-tauri/tests/platform_contract.rs` pins `E4`: verifies runnable vs. storable script types, human-readable unrunnable explanations for cross-platform/unknown script types, native path normalization, and browser fallback contracts
- [x] Each pinning test file covers only `preserve` expectations (no `fix-bug` or `may-change` assertions mixed in)
- [x] `.github/workflows/ci.yml` runs `cargo test --lib --tests` (instead of `cargo test --lib` only) so integration tests in `src-tauri/tests/*.rs` execute on both Windows and macOS CI
- [x] All tests pass on today's code via `cargo test --lib --tests`, and `cargo clippy --all-targets -- -D warnings` is clean on Windows and macOS
- [x] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(001)` in the code wherever it lives in code

## Compromises allowed

None planned.

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(001)` comment, where 001 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## User stories addressed

- User story 1: As an Orion user moving setups between Windows and macOS, I want encrypted JSON backups (AES-256-GCM + Argon2id, format version 1) and plaintext v1/v2 backups to continue importing and exporting identically, and wrong passwords or damaged files to fail before touching stored data, so that I never lose my workspaces or secrets (`E1`).
- User story 2: As an existing Orion user upgrading the app, I want existing SQLite databases (schema versions 0 through 3) to open and migrate cleanly with `sqlite-vec` registered before opening any connection, so that none of my workspaces, resources, scripts, timers, tasks, env vars, or settings are lost (`E2`).
- User story 4: As a cross-platform user, I want scripts belonging to the other operating system to remain stored, visible, editable, and clearly marked unrunnable with an explanation (never deleted or translated), and unavailable preferred browsers to fall back to the system default, so that round-tripping setups between Windows and macOS stays lossless (`E4`).
