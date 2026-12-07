# 015: Pin global App timer behavior

- **Parent PRD:** `issues/prd.md`
- **Type:** AFK
- **Blocked by:** None, can start immediately

## What to build

Build the frontend characterization safety net covering Orion's global per-workspace timer engine inside the main `App` shell (`E6`). Render the real `App` component with mocked Tauri IPC (following the prior art in `src/utils/platform.test.ts` and `src/components/ExportPasswordDialog.test.tsx`) and deterministic Vitest fake timers (`vi.useFakeTimers`), proving today's timer behavior across workspace switches and Pomodoro completions.

See `issues/prd.md` (Phase 1 — Characterization Safety Net, Testing Decisions) and `docs/expectations.md` (`E6`).

## Acceptance criteria

- [ ] `src/components/__tests__/App.timer.characterization.test.tsx` pins `E6`: per-workspace stopwatch and Pomodoro timers ticking accurately under fake timers while switching workspaces, stopping and logging session durations, and Pomodoro completion logging the session, triggering the beep/alert notification, and showing the completion toast
- [ ] The test file pins only `preserve` behaviors, runs deterministically in milliseconds, and passes on today's unmodified code
- [ ] `npm test` and `npm run build` pass cleanly with zero TypeScript errors
- [ ] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(015)` in the code wherever it lives in code

## Compromises allowed

None planned.

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(015)` comment, where 015 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## User stories addressed

- User story 6: As a user tracking focus time across projects, I want per-workspace stopwatch and Pomodoro timers to keep ticking while I switch workspaces, and Pomodoro completion to log the session, play the beep, and request the alert window, so that my time tracking stays reliable (`E6`).
