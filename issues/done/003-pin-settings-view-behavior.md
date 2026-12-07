# 003: Pin SettingsView behavior

- **Parent PRD:** `issues/prd.md`
- **Type:** AFK
- **Blocked by:** None, can start immediately

## What to build

Build the frontend characterization safety net covering Orion's three-tab Settings view (`E5`). Render the real `SettingsView` component with mocked API/IPC boundaries (following the prior art in `src/utils/platform.test.ts` and `src/components/ExportPasswordDialog.test.tsx`), proving today's behavior before Settings is split or backup export is hardened.

**Mocking boundary requirement (for `005` compatibility):** Mock `exportBackupToFile` at the `../api/settings` module boundary rather than mocking `@tauri-apps/plugin-fs` (`writeTextFile`) or `@tauri-apps/plugin-dialog` (`save`) directly. `SettingsView.characterization.test.tsx` pins `E5` (`preserve`), so `ralph/expectations.py guard` forbids later commits from editing existing lines in it; mocking at `../api/settings` lets `005` move backup file writing into Rust without breaking or editing this test file.

See `issues/prd.md` (Phase 1 — Characterization Safety Net, Testing Decisions) and `docs/expectations.md` (`E5`).

## Acceptance criteria

- [x] `src/components/__tests__/SettingsView.characterization.test.tsx` pins `E5`: tab switching across General, AI Search, and Data; debounced path saves flushing on Enter and unmount; Spotlight shortcut update with rollback on backend rejection; theme switching; AI model status/reindex/remove actions; and encrypted vs. plaintext backup export and import confirmation flows (including wrong-password retry without re-picking the file)
- [x] Backup export assertions mock `exportBackupToFile` at the `../api/settings` boundary (no assertions on `@tauri-apps/plugin-fs` `writeTextFile` or frontend `save()` calls) so `005` can move file saving to Rust without modifying this `preserve` test file
- [x] The test file pins only `preserve` behaviors, runs deterministically in milliseconds, and passes on today's unmodified code
- [x] `npm test` and `npm run build` pass cleanly with zero TypeScript errors
- [x] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(003)` in the code wherever it lives in code

## Compromises allowed

None planned.

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(003)` comment, where 003 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## User stories addressed

- User story 5: As an Orion user configuring preferences, I want all three Settings tabs (General, AI Search, Data) — including debounced path saves that flush on Enter and unmount, Spotlight shortcut rebinding with rollback on conflict, theme switching, and backup export/import confirmation flows — to behave identically after Settings is restructured (`E5`).
