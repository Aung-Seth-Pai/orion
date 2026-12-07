# 012: Extract shared Settings controls and General + AI Search tabs

- **Parent PRD:** `issues/prd.md`
- **Type:** AFK
- **Blocked by:** `issues/003-pin-settings-and-app-timer-behavior.md`

## What to build

Begin breaking up the 1,049-line Settings screen (`E5`, `N3`) with zero user-visible behavior change. Extract the shared small form controls (`DebouncedPathInput`, `Toggle`) and pull out two cohesive, self-contained tab modules under `src/components/settings/`: **GeneralSettingsTab** (autostart, Spotlight shortcut with conflict rollback, IDE/Python/Node paths, Pomodoro length, theme picker, log folder, updater) and **AiSearchSettingsTab** (model status, download/reindex, remove model, privacy note). Each extracted tab owns its own state, effects, and IPC calls instead of prop-drilling setters from `SettingsView`.

See `issues/prd.md` (Phase 4 — Settings UI Deep-Module Extraction, Interim States) and `docs/expectations.md` (`E5`, `N3`).

## Acceptance criteria

- [ ] Shared controls (`DebouncedPathInput`, `Toggle`) live in a small shared module under `src/components/settings/` without changing debounced save / Enter / unmount flush behavior
- [ ] `GeneralSettingsTab` and `AiSearchSettingsTab` are self-contained components managing their own tab state and IPC calls, each cleanly under the `N3` maintainability guideline
- [ ] All `SettingsView` characterization tests from `003` (`E5`), existing frontend unit/contrast/no-raw-colours tests, and `npm run build` pass unmodified
- [ ] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(012)` in the code wherever it lives in code

## Compromises allowed

- [module] `SettingsView.tsx` temporarily hosts extracted General and AI Search tab components alongside inline Data tab state and import/export dialogs until the Data tab is extracted → resolved in `issues/013-extract-settings-data-tab-and-finalize-shell.md`

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(012)` comment, where 012 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## User stories addressed

- User story 5: As an Orion user configuring preferences, I want all three Settings tabs (General, AI Search, Data) — including debounced path saves that flush on Enter and unmount, Spotlight shortcut rebinding with rollback on conflict, theme switching, and backup export/import confirmation flows — to behave identically after Settings is restructured (`E5`).
- User story 12: As a maintainer new to React, I want the Settings view split into a thin tab shell and three cohesive, self-contained tab modules (General, AI Search, Data) where each tab owns its own state and IPC calls, so that changing one settings area cannot accidentally break another (`N3`).
