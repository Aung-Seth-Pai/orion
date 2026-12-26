# 039: Relocate Automation settings into Modules tab and update Settings expectation (E5)

- **Parent PRD:** `issues/prd-v0.8-modular-workspace.md`
- **Type:** AFK
- **Blocked by:** `issues/038-modular-workspace-foundation-and-modules-tab.md`

## What to build

Complete the Settings decluttering by moving developer-specific inputs (`Default IDE Command` and `Custom Interpreters` — Python and Node.js executable paths) out of `General` and into the `Automation & Developer Tools` module card inside the `Modules` tab, rendered inline whenever the module is enabled (and hidden without clearing stored values when disabled).

Preserve all existing debounced path-input guarantees (500ms debounce, trimmed values, immediate flush on Enter without double-saving, flush on unmount, and rollback with error banner on save failure). Expectation **E5** in `docs/expectations.md` is already marked `may-change` for this change — do **not** edit `docs/expectations.md` in this AFK run; cite `E5` in your commit message when updating `SettingsView.characterization.test.tsx`.

See the PRD's **Implementation Decisions (Settings UI & Expectations)** and **Testing Decisions** sections.

## Acceptance criteria

- [ ] `General` Settings tab no longer renders `Default IDE Command` or `Custom Interpreters` (keeping Theme, Launch on System Startup, Default Browser, Pomodoro Duration, Global Search Shortcut, and Troubleshooting & Updates).
- [ ] In `Settings → Modules`, enabling `Automation & Developer Tools` reveals `Default IDE Command` and `Custom Interpreters` (Python & Node.js paths) inline inside its module card; disabling it hides them without clearing stored `app_settings` values.
- [ ] Moving the inputs preserves 500ms debounced saving, value trimming, immediate Enter flush without double-saving, unmount flush, and rollback on persistence error.
- [ ] Settings characterization tests cover four-tab navigation, calm General tab, and inline Automation settings behavior inside `Modules` (and the commit message cites `E5` per `ralph/expectations.py`; `docs/expectations.md` is left untouched).
- [ ] `tsc`, `vitest`, `cargo test --lib`, and `cargo clippy -- -D warnings` all pass.
- [ ] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(039)` in the code wherever it lives in code.

## Compromises allowed

None planned.

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(039)` comment, where 039 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## Compromises to resolve

- [ ] [skipped] `Default IDE Command` and `Custom Interpreters` remain on the `General` Settings tab temporarily instead of living inside the `Automation & Developer Tools` module card (and `docs/expectations.md` E5 is not updated yet) → relocated into the `Automation & Developer Tools` card in `Modules` and E5 updated (from `issues/038-modular-workspace-foundation-and-modules-tab.md`)

Before starting, check `issues/compromises.md` for open entries owned by this issue, including any added while earlier issues were implemented, and search the code for their `COMPROMISE(` markers. This issue isn't done until each one is resolved: replaced with the intended design, or kept by an explicit user decision. Then its markers are removed and its register entry is updated.

## User stories addressed

- User story 3: As an everyday user with Automation & Developer Tools off, I want Settings → General to omit Default IDE Command and Custom Interpreters, so that General Settings stays simple and relevant to me.
- User story 6: As a user opening Settings, I want four clear tabs — General, Modules, AI Search, and Data — so that I can manage optional workspace capabilities in one dedicated place.
- User story 8: As a developer who enables Automation & Developer Tools on the Modules tab, I want Default IDE Command and Custom Interpreters (Python and Node.js executable paths) to appear inside the Automation & Developer Tools module card, so that module settings live with the module they configure.
- User story 9: As a developer editing Default IDE Command or Custom Interpreter paths inside the Automation & Developer Tools card, I want my edits to debounce-save after 500ms and flush immediately on Enter or unmount (with rollback on save failure), so that the existing reliable settings behavior is preserved.
