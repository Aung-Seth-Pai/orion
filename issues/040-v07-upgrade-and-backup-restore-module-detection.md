# 040: v0.7 upgrade and Personal Backup restore module auto-detection

- **Parent PRD:** `issues/prd-v0.8-modular-workspace.md`
- **Type:** AFK
- **Blocked by:** `issues/038-modular-workspace-foundation-and-modules-tab.md`

## What to build

Wire the backend module-defaults engine (`ensure_module_defaults`) into the full Personal Backup restore path and verify complete v0–v3 database upgrade and backup round-trip safety:

- Full Personal Backup export (`.json`, encrypted and plaintext) continues exporting **all** tables unconditionally (tasks, scripts, env vars, timers, resources, workspaces, and `app_settings`) even when `Tasks` or `Automation & Developer Tools` are toggled OFF (**E1**).
- Immediately after full Personal Backup restore replaces the database tables, run `ensure_module_defaults` in the same connection/transaction so:
  - Restoring a v0.7 Personal Backup (which has no `module.*.enabled` keys) automatically enables `Automation & Developer Tools` if the restored data contains any workspace/global script, env var, custom Python/Node path, or non-default IDE command (and sets it OFF if none exist).
  - Restoring a v0.8 Personal Backup (which already contains explicit `module.*.enabled` keys) preserves those saved toggle choices verbatim.
- Ensure the main frontend shell reloads module state after a full backup restore (`onDataReplaced`) so the UI immediately reflects the restored/auto-detected module states without restarting.

See the PRD's **Implementation Decisions (Database, Backups & `.orionpack` Compatibility)** and **Testing Decisions** sections.

## Acceptance criteria

- [ ] Personal Backup export captures all tables (including tasks, scripts, env vars, and module settings) regardless of which modules are toggled OFF.
- [ ] Restoring a v0.7 Personal Backup containing scripts, env vars, or custom IDE/interpreter settings auto-enables `module.automation.enabled = "true"`; restoring a v0.7 backup without developer data sets it to `"false"`.
- [ ] Restoring a v0.8 Personal Backup preserves its explicit `module.tasks.enabled` and `module.automation.enabled` values verbatim (even when Automation is explicitly OFF while scripts exist).
- [ ] After a full backup restore in the UI, the main app shell re-hydrates module states so workspace and Settings immediately match the restored database.
- [ ] Rust contract tests verify v0–v3 DB migration + module defaults, v0.7 backup restore auto-detection, v0.8 backup restore preservation, and full-table export when modules are OFF (keeping E1 and E2 green).
- [ ] `tsc`, `vitest`, `cargo test --lib`, and `cargo clippy -- -D warnings` all pass.
- [ ] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(040)` in the code wherever it lives in code.

## Compromises allowed

None planned.

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(040)` comment, where 040 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## Compromises to resolve

- [ ] [skipped] Full Personal Backup restore does not yet invoke `ensure_module_defaults` after replacing the database → wired into full backup restore with frontend state refresh and contract tests (from `issues/038-modular-workspace-foundation-and-modules-tab.md`)

Before starting, check `issues/compromises.md` for open entries owned by this issue, including any added while earlier issues were implemented, and search the code for their `COMPROMISE(` markers. This issue isn't done until each one is resolved: replaced with the intended design, or kept by an explicit user decision. Then its markers are removed and its register entry is updated.

## User stories addressed

- User story 15: As an existing v0.7 user upgrading to v0.8 who already has at least one workspace script, global script, environment variable, custom Python/Node path, or custom Default IDE command, I want Orion to automatically enable Automation & Developer Tools on first startup, so that none of my existing developer workflow appears to have vanished.
- User story 16: As an existing v0.7 user upgrading to v0.8 who has never created scripts, environment variables, or custom IDE/interpreter settings, I want Automation & Developer Tools to default to OFF, so that I immediately benefit from the cleaner v0.8 workspace.
- User story 17: As a v0.8 user who explicitly turns Automation & Developer Tools OFF even though I still have stored scripts, I want Orion to respect my explicit OFF setting across restarts, so that auto-detection never overrides my deliberate choice.
- User story 18: As a user exporting a Personal Backup, I want all database tables (including tasks, scripts, environment variables, timers, and module settings) to be backed up regardless of which modules are currently OFF, so that my personal backup is always complete.
- User story 19: As a user restoring an older v0.7 Personal Backup (which has no module toggle keys), I want Orion to restore all tables and run the same auto-detection rule for Automation & Developer Tools, so that restored v0.7 scripts and environment variables are immediately visible.
- User story 20: As a user restoring a v0.8 Personal Backup, I want my saved module toggle choices from that backup to be restored verbatim, so that my workspace layout matches the backed-up state.
