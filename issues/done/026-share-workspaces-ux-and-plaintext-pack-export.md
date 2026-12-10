# 026: Share Workspaces UX and plaintext pack export (tracer bullet)

- **Parent PRD:** `issues/prd.md`
- **Type:** AFK
- **Blocked by:** None, can start immediately

## What to build

Build the end-to-end tracer bullet for workspace sharing: splitting Settings → Data into **Personal Backup** and **Share Workspaces**, adding a **Share workspace…** action in the workspace header, and exporting selected workspaces to a privacy-safe plaintext `.orionpack` file.

- **Path Portability (new, deep, pure):** Transform local resources (folders and `file://` links) according to export mode (`portable_stubs`, `full_paths`, `exclude`). Portable stubs strip all directory components, drive letters, and usernames (bare folder name for folders; `file:<filename>` for file links). Also expose the unlinked check reusing the existing platform check for native absolute paths.
- **Pack Codec (build side, new, deep):** Build camelCase JSON `.orionpack` payloads with `orionExport: "workspace-pack"`, `packVersion: 1`, `exportedAt`, `appVersion`, `sourceOs`, and arrays `workspaces`, `resources`, `automationScripts`, `tasks`, `envVarKeys` — deliberately omitting any top-level `version` field so v0.6 Restore rejects it. Apply privacy rules: env var keys only (never values), tasks off by default and always unchecked when included, no timer logs or timer-reset markers, no global scripts, browser preference reset to `default` and profile names dropped, local paths transformed by Path Portability.
- **IPC command `export_pack_to_file`:** Opens the native save dialog in Rust with a suggested `.orionpack` filename (workspace slug for single-select, `orion-workspaces.orionpack` for multi-select), performs zero DB work on cancel, builds the full pack before touching the destination file, and writes atomically/safely so errors leave existing files untouched. Update `commands_contract.rs` for the new command while preserving all 44 existing contracts.
- **Frontend:** Split Settings → Data into **Personal Backup** (unchanged) and **Share Workspaces** (*Export selected…* and a placeholder *Import shared pack…*). Add a *Share workspace…* icon action in the workspace header that opens the **Share Export dialog** pre-selected to that workspace. Include workspace multi-select, checkboxes (Scripts on, Env var keys on, Tasks off), and local-paths radio (Portable stubs default, Include full paths, Exclude local items).

See `issues/prd.md` sections **Solution (Workspace sharing, Exporting a pack)**, **User Stories (26–28, 32–42, 46–48)**, **Implementation Decisions (Path Portability, Pack Codec, New IPC commands, Frontend)**, and **Testing Decisions**.

## Acceptance criteria

- [x] Path Portability unit tests cover Windows and macOS path shapes for portable stubs, full paths, exclude mode, and unlinked detection (host-gated where appropriate)
- [x] Pack Codec contract tests verify camelCase `.orionpack` schema, absence of top-level `version`, v0.6-safety (full-backup parser rejects the pack without touching the DB), privacy rules (no env values, unchecked/omitted tasks, no timers/reset markers, no global scripts, reset browser prefs/profiles), and local path modes
- [x] `export_pack_to_file` IPC command is registered, uses camelCase JSON, suggests a `.orionpack` filename, does no DB read on cancel, leaves existing files untouched on error, and passes `commands_contract.rs` and `security_config.rs` (no wildcard frontend write grants)
- [x] Settings → Data renders distinct **Personal Backup** and **Share Workspaces** sections; workspace header has a *Share workspace…* action opening the Share Export dialog pre-selected
- [x] Share Export dialog has workspace multi-select, correct checkbox defaults (Scripts on, Env var keys on, Tasks off), and local-paths radio defaulting to Portable stubs
- [x] Frontend Vitest/RTL tests cover the split Data tab, workspace header pre-selection, and Share Export dialog defaults and submission
- [x] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(026)` in the code wherever it lives in code

## Compromises allowed

- [skipped] Optional password encryption in Share Export dialog and `export_pack_to_file` instead of full encrypted pack export → resolved in `issues/027-script-secret-scanner-and-pack-encryption.md`
- [skipped] Inline script secret-scan warnings before export instead of pre-export secret scanning → resolved in `issues/027-script-secret-scanner-and-pack-encryption.md`
- [skipped] *Import shared pack…* button wired as disabled placeholder instead of opening Import Preview → resolved in `issues/028-additive-pack-import-and-restore-guard.md`
- [skipped] Real-desktop verification of native `.orionpack` save dialog instead of automated desktop UI testing → resolved in `issues/031-real-desktop-qa-walkthrough-v070.md`

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(026)` comment, where 026 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## User stories addressed

- User story 26: As an Orion user, I want Settings → Data split into a "Personal Backup" section and a "Share Workspaces" section, so that I never confuse a destructive restore with an additive import.
- User story 27: As an Orion user, I want separate Restore and Import-shared-pack buttons, so that I cannot wipe my setup by accident.
- User story 28: As an Orion user, I want a "Share workspace…" action in each workspace header, so that I can share the one I'm looking at without a detour through Settings.
- User story 32: As an Orion user, I want to choose one or several workspaces to export, so that I can share exactly the curated set I mean.
- User story 33: As an Orion user, I want the scripts checkbox on by default, so that project packs keep their automation.
- User story 34: As an Orion user, I want the env-var-keys checkbox on by default, exporting names but never values, so that the recipient knows what the scripts expect without my secrets leaking.
- User story 35: As an Orion user, I want the tasks checkbox off by default, so that my personal to-do progress doesn't leak.
- User story 36: As an Orion user who includes tasks, I want them exported unchecked, so that the recipient gets a fresh checklist.
- User story 37: As an Orion user, I want timer logs and totals never exported, so that my study habits stay private.
- User story 38: As an Orion user, I want global (workspace-less) scripts left out, so that a pack contains only what belongs to the chosen workspaces.
- User story 39: As an Orion user, I want browser preferences reset and profile names dropped, so that identity-revealing profile names never leave my machine and the recipient's own default browser applies.
- User story 40: As an Orion user, I want local paths exported as portable stubs (title plus file/folder name) by default, so that my username and folder layout stay private.
- User story 41: As an Orion user moving a pack between my own machines, I want an option to include full local paths, so that the items work immediately.
- User story 42: As an Orion user, I want an option to exclude local items entirely, so that a pack contains web links only.
- User story 46: As an Orion user, I want the save dialog to suggest a sensible `.orionpack` file name based on the selection, so that the file is easy to recognise.
- User story 47: As an Orion user who cancels the save dialog, I want nothing written and no work done, so that cancelling is free.
- User story 48: As an Orion user, I want a failed export (bad password, write error) to leave any existing file untouched, so that errors never corrupt files.
