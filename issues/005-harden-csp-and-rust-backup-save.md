# 005: Enable strict CSP and move backup file saving to Rust

- **Parent PRD:** `issues/prd.md`
- **Type:** AFK
- **Blocked by:**
  - `issues/001-pin-backend-db-backup-platform-contracts.md`
  - `issues/003-pin-settings-view-behavior.md`

## What to build

Fix `E9` by locking down Orion's webview security perimeter across both backend configuration and the backup export flow. Move both the native save dialog and writing the exported backup file into a Rust command (using `tauri-plugin-dialog` on the Rust side so the webview never passes arbitrary filesystem paths to Rust), update `exportBackupToFile` in `src/api/settings.ts` to invoke it, remove the wildcard `fs:allow-write-text-file` (`path: "**"`) grant from Tauri capabilities, and replace `"csp": null` in the Tauri config with a strict Content Security Policy that still permits Orion's bundled assets, Tailwind styles, themes, and Web Audio beep. Keep the existing `export_all_data` command contract intact for `E3`.

See `issues/prd.md` (Phase 2 — Security and Privacy Fixes, Risks and Mitigations) and `docs/expectations.md` (`E9`).

## Acceptance criteria

- [ ] A new Rust command opens the native save dialog (`orion_backup.json` / `.json` filter) on the Rust side and writes the exported JSON directly to the chosen path (returning `Option<String>` — `None` if cancelled), so the webview never passes arbitrary paths to Rust and no frontend wildcard filesystem write is required; `exportBackupToFile` in `src/api/settings.ts` calls it while keeping the existing `export_all_data` command working for `E3` and preserving cancelled-dialog behavior (no Argon2id work done if the user cancels)
- [ ] Tauri capabilities (`src-tauri/capabilities/default.json`) no longer grant `fs:allow-write-text-file` with `"path": "**"`
- [ ] `src-tauri/tauri.conf.json` configures a non-null, strict Content Security Policy disallowing arbitrary remote scripts and `unsafe-eval` while allowing Orion's local assets, styles, and Web Audio
- [ ] `src-tauri/tests/security_config.rs` pins `E9` by asserting `tauri.conf.json` has a non-null CSP with required directives and `capabilities/default.json` contains no wildcard `**` filesystem write grants
- [ ] Existing frontend Settings characterization tests (`003`) and backend tests (`001`) stay green, and `npm run build` + `cargo clippy --lib --all-targets -- -D warnings` pass
- [ ] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(005)` in the code wherever it lives in code

## Decisions

- **Rust-owned save dialog + write (decided 2026-12-07):** Open the native save dialog inside Rust and write directly to the user-selected path instead of accepting an arbitrary path string from the frontend. This prevents a compromised webview from asking Rust to overwrite arbitrary files on disk.

## Compromises allowed

- [skipped] Real-desktop visual rendering (all three windows, themes) and Web Audio Pomodoro beep verification under the new CSP are deferred to human desktop QA instead of automated browser-engine tests → resolved in `issues/014-refresh-map-verify-budgets-and-desktop-qa.md`

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(005)` comment, where 005 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## User stories addressed

- User story 9: As a security-conscious user, I want Orion's webview to enforce a strict Content Security Policy and never hold wildcard write permission across my filesystem, while backup export still lets me choose a save location and write my backup file cleanly, so that the frontend attack surface is minimized (`E9`).
