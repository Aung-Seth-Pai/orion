# 038: Modular workspace foundation, Settings → Modules tab, and dynamic Workspace UI

- **Parent PRD:** `issues/prd-v0.8-modular-workspace.md`
- **Type:** AFK
- **Blocked by:** None, can start immediately

## What to build

Build the end-to-end tracer bullet for Orion v0.8.0's modular workspace architecture across the Rust backend and React frontend:

1. **Backend Module State & Upgrade Engine:** Introduce a cohesive Rust module defining Orion's optional modules (`Tasks`, `Automation`), their `app_settings` keys (`module.tasks.enabled`, `module.automation.enabled`), default states (`Tasks`: ON, `Automation`: OFF), query helpers over a SQLite connection, and an idempotent `ensure_module_defaults` routine wired into database startup initialization. When `module.automation.enabled` is unset, auto-enable it (`"true"`) if the database already contains any workspace/global script, workspace env var, non-empty `python_path` or `node_path`, or non-default `default_ide` (differing from `"code"`); otherwise persist `"false"`. Never overwrite already-set explicit keys.
2. **Frontend Module Registry & State Hook:** Introduce a lightweight, static declarative TypeScript module registry describing `Tasks` and `Automation & Developer Tools` (ID, setting key, name, description, default state, and UI descriptors), zero new dependencies, hydrated from `app_settings` via existing IPC commands (preserving E3) with optimistic toggle persistence and rollback on error.
3. **Settings Shell & `Modules` Tab:** Expand the Settings header from three tabs to four (`General`, `Modules`, `AI Search`, `Data`). Render each registered module in the `Modules` tab as a card with name, description, and accessible on/off toggle.
4. **Dynamic Workspace UI:** Pass enabled-module state into the workspace panel so toggling `Tasks` OFF hides the Tasks section and its divider, and toggling `Automation & Developer Tools` OFF hides the Scripts section (workspace scripts, global scripts, Environment Variables trigger), its divider, and the folder card's IDE & Terminal quick-launch buttons (leaving folders with a clean `Open` button). Focus Timer (header hourglass, stopwatch/Pomodoro widget, Pomodoro hairline, Pomodoro setting, sidebar constellation marks) stays always-on Core. Toggling a module OFF never deletes SQLite data or `vec_items`.

See the PRD's **Solution**, **Implementation Decisions (Module Architecture & Registry, Core vs. Module Surface Boundaries)**, and **Testing Decisions** sections for full details.

## Acceptance criteria

- [x] On a fresh database, `module.tasks.enabled` defaults to `"true"` and `module.automation.enabled` defaults to `"false"`; workspace shows Resources, Focus Timer, and Tasks, omits Scripts/EnvVars and folder IDE/Terminal buttons, and shows no onboarding banners or popups.
- [x] Opening an existing v0.7 database with any workspace script, global script, env var, custom Python/Node path, or non-default IDE command auto-enables `module.automation.enabled = "true"`; an empty/default v0.7 database sets it to `"false"`; explicit `"true"`/`"false"` values are never overwritten on subsequent startups.
- [x] Settings displays four tabs (`General`, `Modules`, `AI Search`, `Data`), and `Modules` renders toggle cards for `Tasks` and `Automation & Developer Tools`.
- [x] Toggling a module in `Settings → Modules` persists via `app_settings`, immediately updates the workspace UI when returning to a workspace, rolls back and surfaces an error banner if persistence fails, and never deletes underlying SQLite data.
- [x] Turning `Automation & Developer Tools` OFF hides ScriptsSection, its divider, and folder IDE/Terminal buttons (leaving a clean `Open` button); turning it back ON restores everything with existing data intact.
- [x] Turning `Tasks` OFF hides TasksSection and its divider; turning it back ON restores existing tasks intact.
- [x] Rust unit/contract tests cover the backend module engine and DB startup initialization; Vitest tests cover the frontend module registry, `Modules` tab toggle & rollback, and `ResourcesPanel` dynamic visibility.
- [x] `tsc`, `vitest`, `cargo test --lib`, and `cargo clippy -- -D warnings` all pass.
- [x] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(038)` in the code wherever it lives in code.

## Compromises allowed

- [skipped] `Default IDE Command` and `Custom Interpreters` remain on the `General` Settings tab temporarily instead of living inside the `Automation & Developer Tools` module card (and `docs/expectations.md` E5 is not updated yet) → resolved in `issues/039-relocate-automation-settings-and-update-e5.md`
- [skipped] Full Personal Backup restore does not yet invoke `ensure_module_defaults` after replacing the database → resolved in `issues/040-v07-upgrade-and-backup-restore-module-detection.md`
- [skipped] Share Export dialog and `.orionpack` import planner do not yet hide or hard-skip disabled modules → resolved in `issues/041-module-aware-share-export-safe-pack-import-and-fixtures.md`
- [skipped] Spotlight UI, Rust `search_all`, and cross-window sync do not yet enforce `Automation` module visibility → resolved in `issues/042-module-aware-spotlight-search-and-cross-window-sync.md`
- [skipped] Real-desktop verification across `main` and `spotlight` windows, bundle budget (N1/N2) verification, and `docs/system-map.md` refresh are deferred to QA → resolved in `issues/043-real-desktop-qa-and-budget-verification-v080.md`

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(038)` comment, where 038 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## User stories addressed

- User story 1: As an everyday user installing Orion v0.8.0 for the first time, I want Workspaces, Resources, Focus Timer, and Tasks enabled by default while Automation & Developer Tools is off, so that the workspace feels calm and free of technical jargon.
- User story 2: As an everyday user with Automation & Developer Tools off, I want folder resource cards to show only a clean Open button (without IDE or Terminal icons), so that I am not confused by developer launchers.
- User story 4: As an everyday user on a fresh install, I want no nagging onboarding banners or popups advertising disabled modules in my workspace, so that I can focus on my work immediately.
- User story 5: As a developer installing Orion v0.8.0 for the first time, I want to enable Automation & Developer Tools with one toggle in Settings → Modules, so that Scripts, Global Scripts, Environment Variables, folder IDE/Terminal buttons, and IDE/Interpreter settings appear immediately across the app.
- User story 6: As a user opening Settings, I want four clear tabs — General, Modules, AI Search, and Data — so that I can manage optional workspace capabilities in one dedicated place.
- User story 7: As a user on the Modules tab, I want to see each module's name, concise description, and on/off toggle, so that I understand what each module adds before enabling or disabling it.
- User story 10: As a user toggling a module when persistence fails, I want the toggle to roll back to its previous state and surface an error banner, so that the UI never lies about what is saved.
- User story 11: As a user who toggles Tasks OFF, I want the Tasks section (and its divider) to disappear from every workspace view, so that I can use Orion purely as a resource launcher and focus timer.
- User story 12: As a user who toggles Automation & Developer Tools OFF, I want the Scripts section (including global scripts and Environment Variables), its divider, and folder IDE/Terminal buttons to disappear immediately, while my Focus Timer and Resources remain untouched.
- User story 13: As a user who toggles Tasks or Automation & Developer Tools OFF and later turns it back ON, I want all my existing tasks, workspace scripts, global scripts, environment variables, custom interpreter paths, and semantic embeddings to still be intact, so that toggling a module never causes data loss.
- User story 15: As an existing v0.7 user upgrading to v0.8 who already has at least one workspace script, global script, environment variable, custom Python/Node path, or custom Default IDE command, I want Orion to automatically enable Automation & Developer Tools on first startup, so that none of my existing developer workflow appears to have vanished.
- User story 16: As an existing v0.7 user upgrading to v0.8 who has never created scripts, environment variables, or custom IDE/interpreter settings, I want Automation & Developer Tools to default to OFF, so that I immediately benefit from the cleaner v0.8 workspace.
- User story 17: As a v0.8 user who explicitly turns Automation & Developer Tools OFF even though I still have stored scripts, I want Orion to respect my explicit OFF setting across restarts, so that auto-detection never overrides my deliberate choice.
