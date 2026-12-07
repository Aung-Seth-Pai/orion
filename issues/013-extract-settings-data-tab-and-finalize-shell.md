# 013: Extract Data tab and finalize thin SettingsView shell

- **Parent PRD:** `issues/prd.md`
- **Type:** AFK
- **Blocked by:**
  - `issues/005-harden-csp-and-rust-backup-save.md`
  - `issues/012-extract-settings-controls-general-and-ai-tabs.md`

## What to build

Complete the Settings UI deep-module split (`E5`, `N3`) by extracting the **Data** tab (`DataSettingsTab`) — owning the export password trigger, file picker, encrypted/plaintext import inspection, replacement confirmation dialog, wrong-password retry state, and cross-platform unrunnable-script summary (`describeUnrunnable`) — and slimming `SettingsView.tsx` down to a clean tab shell (~120–150 lines). Remove the mixed-ownership compromise introduced in `012`.

See `issues/prd.md` (Phase 4 — Settings UI Deep-Module Extraction, Interim States) and `docs/expectations.md` (`E5`, `N3`).

## Acceptance criteria

- [ ] `DataSettingsTab` under `src/components/settings/` owns all Data tab state, export/import triggers (using the hardened Rust backup save from `005`), confirmation dialog, and `describeUnrunnable` formatting
- [ ] `SettingsView.tsx` is reduced to tab navigation and layout framing with no leftover inline tab state or dialogs, and all three tab modules meet `N3`
- [ ] All `SettingsView` characterization tests from `003` (`E5`), design-token/no-raw-colours tests, and `npm run build` pass unmodified
- [ ] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(013)` in the code wherever it lives in code

## Compromises allowed

None planned.

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(013)` comment, where 013 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## Compromises to resolve

- [ ] [module] Mixed-ownership `SettingsView.tsx` hosting extracted tabs alongside inline Data tab state/dialogs → thin tab shell delegating to three self-contained tab modules (from `issues/012-extract-settings-controls-general-and-ai-tabs.md`)

Before starting, check `issues/compromises.md` for open entries owned by this issue, including any added while earlier issues were implemented, and search the code for their `COMPROMISE(` markers. This issue isn't done until each one is resolved: replaced with the intended design, or kept by an explicit user decision. Then its markers are removed and its register entry is updated.

## User stories addressed

- User story 5: As an Orion user configuring preferences, I want all three Settings tabs (General, AI Search, Data) — including debounced path saves that flush on Enter and unmount, Spotlight shortcut rebinding with rollback on conflict, theme switching, and backup export/import confirmation flows — to behave identically after Settings is restructured (`E5`).
- User story 12: As a maintainer new to React, I want the Settings view split into a thin tab shell and three cohesive, self-contained tab modules (General, AI Search, Data) where each tab owns its own state and IPC calls, so that changing one settings area cannot accidentally break another (`N3`).
