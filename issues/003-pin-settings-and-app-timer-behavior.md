# 003: Pin SettingsView and global App timer behavior

- **Parent PRD:** `issues/prd.md`
- **Type:** AFK
- **Blocked by:** None, can start immediately

## What to build

Build the frontend characterization safety net covering Orion's two most critical untested UI surfaces: the three-tab Settings view (`E5`) and the global per-workspace timer engine inside the main app shell (`E6`). Both suites render the real React components with mocked Tauri IPC (following the prior art in `src/utils/platform.test.ts` and `src/components/ExportPasswordDialog.test.tsx`) and deterministic fake timers, proving today's behavior before Settings is split or backup export is hardened.

See `issues/prd.md` (Phase 1 — Characterization Safety Net, Testing Decisions) and `docs/expectations.md` (`E5`, `E6`).

## Acceptance criteria

- [ ] `src/components/__tests__/SettingsView.characterization.test.tsx` pins `E5`: tab switching across General, AI Search, and Data; debounced path saves flushing on Enter and unmount; Spotlight shortcut update with rollback on backend rejection; theme switching; AI model status/reindex/remove actions; and encrypted vs. plaintext backup export and import confirmation flows (including wrong-password retry without re-picking the file)
- [ ] `src/components/__tests__/App.timer.characterization.test.tsx` pins `E6`: per-workspace stopwatch and Pomodoro timers ticking accurately under fake timers while switching workspaces, stopping and logging session durations, and Pomodoro completion logging the session, triggering the alert notification, and showing the completion toast
- [ ] Both test files pin only `preserve` behaviors, run deterministically in milliseconds, and pass on today's unmodified code
- [ ] `npm test` and `npm run build` pass cleanly with zero TypeScript errors
- [ ] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(003)` in the code wherever it lives in code

## Compromises allowed

None planned.

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(003)` comment, where 003 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## User stories addressed

- User story 5: As an Orion user configuring preferences, I want all three Settings tabs (General, AI Search, Data) — including debounced path saves that flush on Enter and unmount, Spotlight shortcut rebinding with rollback on conflict, theme switching, and backup export/import confirmation flows — to behave identically after Settings is restructured (`E5`).
- User story 6: As a user tracking focus time across projects, I want per-workspace stopwatch and Pomodoro timers to keep ticking while I switch workspaces, and Pomodoro completion to log the session, play the beep, and request the alert window, so that my time tracking stays reliable (`E6`).
