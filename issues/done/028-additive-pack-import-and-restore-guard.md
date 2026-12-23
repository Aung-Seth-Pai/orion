# 028: Additive pack import (tracer bullet: preview, validation, atomic apply, Restore guard)

- **Parent PRD:** `issues/prd.md`
- **Type:** AFK
- **Blocked by:** `issues/026-share-workspaces-ux-and-plaintext-pack-export.md`

## What to build

Build the end-to-end tracer bullet for importing plaintext `.orionpack` files additively, plus the safety guard in full-backup Restore so packs can never wipe a user's database.

- **Pack Codec (classify & parse):** Classify raw file text as encrypted (password needed), full backup (version 1 or 2), workspace pack (`orionExport: "workspace-pack"`), or invalid (bad JSON, unknown format, unsupported `packVersion`, oversize input exceeding backup size limits).
- **Full-backup Restore guard:** Update `import_data` (full-backup Restore) to classify with Pack Codec first and refuse any `.orionpack` with a clear message directing the user to *Import shared pack…*, leaving all existing backup Restore behavior unchanged.
- **Import Planner & atomic apply (new, deep, pure over snapshot + thin SQLite transaction):**
  - Build the preview model: workspaces in the pack, item counts, conflict detection by trimmed case-insensitive workspace name, and the scripts list (titles and types) for user review.
  - Validate every incoming row with the same rules as manual creation (link schemes `http`/`https`/`file` plus stub forms, field length limits, non-empty titles); keep unknown/foreign-OS script types verbatim (inert with a reason, never auto-executed); skip invalid individual rows with reasons while importing valid rows.
  - Mint fresh IDs for every imported row so re-importing never collides with existing data; append new workspaces after the current maximum workspace sort order.
  - Apply inside a single SQLite transaction (all-or-nothing rollback on failure) and return a summary covering counts added/skipped per kind, skip reasons, unrunnable scripts, env vars needing values, and the ID of the first imported workspace.
- **IPC commands:** Add `preview_workspace_pack` (read-only) and `import_workspace_pack` (planner + atomic apply), and update `commands_contract.rs`.
- **Frontend:** Wire the *Import shared pack…* button in Settings → Data (accepting `.orionpack` and `.json`) to open the **Import Preview dialog** with workspace checkboxes (all checked by default), conflict flags (Skip-only in this tracer bullet), a scripts-review notice with expandable list, import confirmation, summary view, and automatic selection of the first imported workspace.

See `issues/prd.md` sections **Solution (Importing a pack)**, **User Stories (29, 31, 49, 51–53, 58–65, 72–73)**, **Implementation Decisions (Pack Codec, Import Planner, Full-backup Restore, New IPC commands, Frontend)**, and **Testing Decisions**.

## Acceptance criteria

- [x] Pack Codec classifies plaintext v1/v2 backups, encrypted envelopes, `.orionpack` files, unsupported `packVersion`, malformed JSON, and oversize payloads cleanly
- [x] Full-backup Restore refuses a `.orionpack` with a clear message pointing to Import shared pack without modifying the database; v0.6-safety contract test confirms the legacy backup parser rejects packs
- [x] Import Planner validates all rows, skips invalid individual rows with reasons, preserves unknown/foreign-OS scripts verbatim (never executing them), mints fresh IDs, appends workspaces at the bottom of the sidebar, and rolls back atomically on forced DB failure
- [x] `preview_workspace_pack` and `import_workspace_pack` IPC commands are registered with camelCase JSON and pinned in `commands_contract.rs`
- [x] Settings → Data *Import shared pack…* button opens the Import Preview dialog showing workspace checkboxes, conflict flags, expandable scripts-review notice, and post-import summary, then selects the first imported workspace
- [x] Rust integration/contract tests and Vitest/RTL frontend tests cover classification, Restore refusal, validation/skipping, atomic rollback, fresh IDs, summary counts, and the Import Preview UI
- [x] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(028)` in the code wherever it lives in code

## Compromises allowed

- [skipped] Encrypted pack password prompt in Import Preview instead of up-front password unsealing → resolved in `issues/029-conflict-merge-copy-encrypted-and-backup-import.md`
- [skipped] Conflict resolution modes (`merge`, `copy`, and "apply to all conflicts") — conflicts only offer Skip instead of full merge/copy/skip → resolved in `issues/029-conflict-merge-copy-encrypted-and-backup-import.md`
- [skipped] Additive import of full personal backups with env values retained instead of supporting backups in Import shared pack → resolved in `issues/029-conflict-merge-copy-encrypted-and-backup-import.md`
- [skipped] Background semantic search indexing for imported items and "Empty" badge in Env Vars editor instead of immediate post-import indexing and empty-var cue → resolved in `issues/030-unlinked-local-items-relinking-and-import-polish.md`

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(028)` comment, where 028 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## Compromises to resolve

- [x] [skipped] *Import shared pack…* button wired as disabled placeholder → active Import shared pack flow opening Import Preview (from `issues/026-share-workspaces-ux-and-plaintext-pack-export.md`)

Before starting, check `issues/compromises.md` for open entries owned by this issue, including any added while earlier issues were implemented, and search the code for their `COMPROMISE(` markers. This issue isn't done until each one is resolved: replaced with the intended design, or kept by an explicit user decision. Then its markers are removed and its register entry is updated.

## User stories addressed

- User story 29: As an Orion user who picks a pack in Restore, I want it refused with guidance to use Import shared pack, so that a partial file never replaces my whole database.
- User story 31: As someone who still runs v0.6, I want opening a pack with Restore to fail with an error rather than wiping my data, so that a newer file format can never destroy an older install.
- User story 49: As a recipient, I want to open a `.orionpack` (or `.json`) file through Import shared pack, so that I can add a shared workspace to my setup.
- User story 51: As a recipient who enters a wrong password or picks a corrupt file, I want a clear error and my data untouched, so that importing is always safe.
- User story 52: As a recipient, I want a preview listing every workspace in the pack with a checkbox (all checked), so that I can import only some of them.
- User story 53: As a recipient, I want each workspace's name to be checked against mine (ignoring case and surrounding spaces), so that duplicates are flagged before anything changes.
- User story 58: As a recipient, I want a notice saying the pack contains N scripts, with their titles and types, so that I review code from someone else before running it.
- User story 59: As a recipient, I want imported scripts never to run automatically, so that a pack cannot execute code on import.
- User story 60: As a recipient, I want scripts for another OS stored verbatim and shown as inert with a reason, so that cross-platform packs behave like cross-platform backups.
- User story 61: As a recipient, I want every item in the pack validated with the same rules as manual entry, so that a malicious pack cannot slip in a javascript: URL or oversized data.
- User story 62: As a recipient, I want invalid individual items skipped and reported while the rest imports, so that one bad row doesn't block the whole pack.
- User story 63: As a recipient, I want structurally invalid files (bad JSON, unknown format, unsupported pack version, too large) rejected outright, so that garbage never reaches my database.
- User story 64: As a recipient, I want the import to happen all-or-nothing in a single step, so that an error or a cancel never leaves a half-imported state.
- User story 65: As a recipient, I want every imported row to receive fresh identifiers, so that a pack can never overwrite or collide with my existing data, even when imported twice.
- User story 72: As a recipient, I want a summary showing items added versus skipped (with reasons) and how many variables need values, so that I know exactly what changed.
- User story 73: As a recipient, I want new workspaces appended to the bottom of the sidebar, with the first imported or merged one selected, so that I can see the result immediately.
