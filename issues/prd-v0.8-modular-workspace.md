# Orion v0.8.0 — UX Decluttering & Modular Workspace Architecture

## Problem Statement

Orion serves two distinct groups of users: everyday users (students, knowledge workers, non-technical creators) who want a calm, lightweight hub for Workspaces, Resources (links and folders), Focus Timer, and Tasks, and tech-savvy users (developers, analysts, power users) who also rely on Automation Scripts, Environment Variables, and IDE/Terminal launchers.

Today, every developer-oriented feature is permanently exposed across the entire application:

1. **Workspace clutter for everyday users.** Every workspace always displays the Automation Scripts section (including global scripts and Environment Variables), and every folder card displays IDE and Terminal quick-launch buttons alongside Open. General Settings also exposes "Default IDE Command" and "Custom Interpreters (Python / Node.js)". For non-technical users, this technical jargon feels bloated and intimidating.
2. **Cluttered sharing and search surfaces.** The "Share workspaces as a pack" dialog always presents checkboxes for Scripts and Environment variable keys, and Spotlight always advertises scripts and the `/script` filter — even when the user never uses automation features.
3. **Pack import safety risk for non-technical recipients.** When sharing `.orionpack` files between users, a recipient who does not use developer automation should not have scripts or environment variable keys silently imported into their database.
4. **No modular foundation for future opt-in capabilities.** Without a clean, lightweight module registry and settings architecture, adding future opt-in capabilities (such as Obsidian integration, Constellation Graph, or a local MCP Desktop Controller) would continue piling UI onto every user by default or require a disruptive rewrite.

## Solution

Orion v0.8.0 introduces a lightweight, declarative **modular workspace architecture** that keeps the default experience calm and fast while letting power users opt into developer tools cleanly:

- **Core (always on):** Workspaces, Resources (links and folders), and the Focus Timer (stopwatch, Pomodoro, accumulated time pill, Pomodoro hairline, Pomodoro duration setting, and sidebar constellation marks).
- **Toggleable Modules (managed in Settings → Modules):**
  - **Tasks** (ON by default on fresh install) — controls the workspace Tasks section, the Tasks export option in Share Workspaces, and task inclusion during additive `.orionpack` import.
  - **Automation & Developer Tools** (OFF by default on fresh install) — controls the full developer surface: the Automation Scripts section (workspace scripts, global scripts, and Environment Variables), folder card IDE and Terminal quick-launch buttons (leaving folders with a clean Open button when OFF), Default IDE Command and Custom Interpreters settings, Scripts and Environment variable keys export options in Share Workspaces, script search and `/script` hints in Spotlight, and script/env-key inclusion during additive `.orionpack` import.
- **Dedicated `Modules` tab in Settings:** Settings expands to four tabs (`General`, `Modules`, `AI Search`, `Data`). Each registered module appears as a card with a title, description, toggle, and optional module-specific settings inline when enabled. Moving `Default IDE Command` and `Custom Interpreters` into the Automation & Developer Tools module card keeps `General` calm for everyday users and gives future opt-in modules a natural home.
- **Calm fresh-install experience:** No onboarding popups, wizards, or banners in the workspace view. Developers enable Automation & Developer Tools in `Settings → Modules` (or learn about it from documentation and pack-import notices).
- **Dynamic UI everywhere:** Toggling a module OFF immediately hides it from the workspace view, Share Workspaces dialog (never silently exporting disabled-module data), and Spotlight (both hints and search results), without ever deleting underlying SQLite data or semantic vectors.
- **Safe `.orionpack` import:** When a recipient imports a `.orionpack` containing items for a disabled module (such as scripts, env var keys, or tasks), those items are **hard-skipped** in the backend and never written to SQLite. The import preview calmly notifies the recipient what will be skipped and how to enable the module in `Settings → Modules` and re-import if desired.
- **Seamless v0.7 upgrades & backups:** Existing v0.7 users upgrading to v0.8 (or restoring an older v0.7 Personal Backup) automatically have **Automation & Developer Tools** enabled if their database already contains any scripts (workspace or global), environment variables, or custom IDE/interpreter settings. Personal Backups continue to export and restore all tables unconditionally, and `.orionpack` files preserve additive forward/backward compatibility at `packVersion: 1`.

## User Stories

### Module defaults & calm first-run experience

1. As an everyday user installing Orion v0.8.0 for the first time, I want Workspaces, Resources, Focus Timer, and Tasks enabled by default while Automation & Developer Tools is off, so that the workspace feels calm and free of technical jargon.
2. As an everyday user with Automation & Developer Tools off, I want folder resource cards to show only a clean Open button (without IDE or Terminal icons), so that I am not confused by developer launchers.
3. As an everyday user with Automation & Developer Tools off, I want Settings → General to omit Default IDE Command and Custom Interpreters, so that General Settings stays simple and relevant to me.
4. As an everyday user on a fresh install, I want no nagging onboarding banners or popups advertising disabled modules in my workspace, so that I can focus on my work immediately.
5. As a developer installing Orion v0.8.0 for the first time, I want to enable Automation & Developer Tools with one toggle in Settings → Modules, so that Scripts, Global Scripts, Environment Variables, folder IDE/Terminal buttons, and IDE/Interpreter settings appear immediately across the app.

### Settings → Modules tab & module-specific settings

6. As a user opening Settings, I want four clear tabs — General, Modules, AI Search, and Data — so that I can manage optional workspace capabilities in one dedicated place.
7. As a user on the Modules tab, I want to see each module's name, concise description, and on/off toggle, so that I understand what each module adds before enabling or disabling it.
8. As a developer who enables Automation & Developer Tools on the Modules tab, I want Default IDE Command and Custom Interpreters (Python and Node.js executable paths) to appear inside the Automation & Developer Tools module card, so that module settings live with the module they configure.
9. As a developer editing Default IDE Command or Custom Interpreter paths inside the Automation & Developer Tools card, I want my edits to debounce-save after 500ms and flush immediately on Enter or unmount (with rollback on save failure), so that the existing reliable settings behavior is preserved.
10. As a user toggling a module when persistence fails, I want the toggle to roll back to its previous state and surface an error banner, so that the UI never lies about what is saved.
11. As a user who toggles Tasks OFF, I want the Tasks section (and its divider) to disappear from every workspace view, so that I can use Orion purely as a resource launcher and focus timer.
12. As a user who toggles Automation & Developer Tools OFF, I want the Scripts section (including global scripts and Environment Variables), its divider, and folder IDE/Terminal buttons to disappear immediately, while my Focus Timer and Resources remain untouched.

### Non-destructive toggling & data preservation

13. As a user who toggles Tasks or Automation & Developer Tools OFF and later turns it back ON, I want all my existing tasks, workspace scripts, global scripts, environment variables, custom interpreter paths, and semantic embeddings to still be intact, so that toggling a module never causes data loss.
14. As a user who toggles Automation & Developer Tools OFF and back ON, I want my previously indexed scripts to be searchable in `/ai` semantic search immediately without needing to re-download the model or reindex, so that toggling feels instant and lossless.

### Upgrade detection & Personal Backup compatibility

15. As an existing v0.7 user upgrading to v0.8 who already has at least one workspace script, global script, environment variable, custom Python/Node path, or custom Default IDE command, I want Orion to automatically enable Automation & Developer Tools on first startup, so that none of my existing developer workflow appears to have vanished.
16. As an existing v0.7 user upgrading to v0.8 who has never created scripts, environment variables, or custom IDE/interpreter settings, I want Automation & Developer Tools to default to OFF, so that I immediately benefit from the cleaner v0.8 workspace.
17. As a v0.8 user who explicitly turns Automation & Developer Tools OFF even though I still have stored scripts, I want Orion to respect my explicit OFF setting across restarts, so that auto-detection never overrides my deliberate choice.
18. As a user exporting a Personal Backup, I want all database tables (including tasks, scripts, environment variables, timers, and module settings) to be backed up regardless of which modules are currently OFF, so that my personal backup is always complete.
19. As a user restoring an older v0.7 Personal Backup (which has no module toggle keys), I want Orion to restore all tables and run the same auto-detection rule for Automation & Developer Tools, so that restored v0.7 scripts and environment variables are immediately visible.
20. As a user restoring a v0.8 Personal Backup, I want my saved module toggle choices from that backup to be restored verbatim, so that my workspace layout matches the backed-up state.

### Share Workspaces (`.orionpack`) export

21. As a user with Automation & Developer Tools OFF opening "Share workspaces as a pack", I want the Scripts and Environment variable keys checkboxes to be hidden and never silently exported, so that I see only options relevant to my active modules and cannot accidentally leak hidden scripts.
22. As a user with Automation & Developer Tools OFF exporting a pack, I want Orion to skip script secret scanning entirely, so that hidden scripts never trigger confusing warnings for data that is not being exported.
23. As a user with Tasks OFF opening "Share workspaces as a pack", I want the Tasks checkbox to be hidden and tasks never silently exported, so that disabled-module data stays out of shared packs.
24. As a user with both Tasks and Automation & Developer Tools OFF opening "Share workspaces as a pack", I want the entire Include section to be cleanly omitted (leaving Workspaces, Local folders & files, and Security), so that there is no empty heading or dead whitespace.
25. As a user with both Tasks and Automation & Developer Tools ON, I want all three Include checkboxes (Scripts, Environment variable keys, Tasks) and script secret-scan warnings to work just as they did in v0.7.

### Safe `.orionpack` import & forward/backward compatibility

26. As an everyday user with Automation & Developer Tools OFF importing a `.orionpack` that contains scripts or environment variable keys, I want Orion to hard-skip all scripts and environment variable keys during import (never writing them to SQLite), so that untrusted packs cannot silently inject scripts into my database.
27. As a recipient importing a `.orionpack` that contains items for a disabled module (Automation & Developer Tools or Tasks), I want the Import Preview dialog to show a calm informational notice stating how many items will be skipped because that module is off and explaining how to enable it in Settings → Modules and re-import, so that I am never surprised by missing items.
28. As a recipient importing a `.orionpack` when a module is OFF, I want no one-click inline toggle in the import dialog that could rush me into enabling Automation from an untrusted pack, so that enabling script execution remains a deliberate choice in Settings → Modules.
29. As a recipient viewing the post-import summary after importing a pack with disabled-module items, I want the summary to accurately reflect that zero items were added for the disabled module and note that they were skipped because the module is off, so that the outcome is completely transparent.
30. As a user importing a `.orionpack` exported by Orion v0.7, I want it to preview and import cleanly in v0.8 without format errors, so that older shared packs remain usable.
31. As a user on Orion v0.8 importing a `.orionpack` exported by a future Orion release (which still uses `packVersion: 1` and adds optional fields for future modules), I want Orion v0.8 to ignore the unknown future fields gracefully and import the supported workspace data cleanly, so that packs remain forward-compatible.

### Spotlight search & cross-window synchronization

32. As a user with Automation & Developer Tools OFF opening Spotlight, I want the search placeholder to say "Search workspaces, links, folders…" (omitting "scripts") and the filter tip to omit `/script`, so that Spotlight reflects my active modules.
33. As a user with Automation & Developer Tools OFF running an unscoped keyword search or `/ai` semantic search in Spotlight, I want stored scripts to be excluded from the results, so that hidden scripts never leak into search results.
34. As a user with Automation & Developer Tools OFF who explicitly types `/script` followed by a query in Spotlight, I want to see a single inert notice explaining that Automation & Developer Tools is off and can be enabled in Settings → Modules, so that the command fails helpfully rather than silently.
35. As a user who toggles Automation & Developer Tools ON or OFF in the main window and then immediately summons Spotlight, I want Spotlight's placeholder, filter hints, and search behavior to reflect the new toggle state without restarting Orion, so that both windows stay in sync.

## Implementation Decisions

### Module Architecture & Registry
- **Backend Module State & Upgrade Engine (new deep Rust module):**
  - Defines the canonical optional module set (`Tasks`, `Automation`), their `app_settings` keys (`module.tasks.enabled`, `module.automation.enabled`), and default states (`Tasks`: ON, `Automation`: OFF).
  - Exposes a query interface over a SQLite connection to check whether a module is enabled (falling back cleanly to its default if unset or unrecognized) and an idempotent `ensure_module_defaults` routine.
  - `ensure_module_defaults` runs on database initialization and immediately after a full Personal Backup restore. For any unset module key:
    - `module.tasks.enabled` is persisted as `"true"`.
    - `module.automation.enabled` is persisted as `"true"` if the database contains any row in `automation_scripts` (workspace or global), any row in `workspace_env_vars`, a non-empty `python_path` or `node_path`, or a `default_ide` value that differs from the default `"code"`; otherwise it is persisted as `"false"`.
    - Already-present explicit keys (`"true"` or `"false"`) are never overwritten.
- **Frontend Module Registry & State Synchronization (new deep TypeScript module):**
  - Static, declarative registry array describing each optional module (`id`, `settingKey`, `name`, `description`, `defaultEnabled`, workspace section binding, optional Settings panel binding, Share Export option metadata, and Spotlight scope/placeholder metadata).
  - Zero dynamic plugin-loader overhead and zero new third-party dependencies, preserving Orion's lightweight footprint and bundle budget (**N1**: ≤ 300 KB raw / ≤ 90 KB gzip).
  - Hydrates module state from `app_settings` via existing settings IPC commands (preserving **E3**: all existing IPC command names and shapes remain unchanged).
  - Broadcasts a cross-window sync event from the main window whenever a module toggle changes (and Spotlight also refreshes on focus as a fallback), keeping the separate Spotlight webview synchronized without restarting.
  - Designed so future opt-in modules (Obsidian Bridge & Constellation Graph, Local AI / MCP Desktop Controller) can be added by appending entries to the registry and mirroring their `ModuleId` on the Rust side without re-architecting Settings, Workspace layout, Share Export, or Spotlight.

### Core vs. Module Surface Boundaries
- **Focus Timer remains always-on Core:** Accumulated time pill, stopwatch/Pomodoro widget, Pomodoro hairline, Pomodoro duration in General Settings, and sidebar constellation marks remain unconditionally active (**E6** preserved unchanged).
- **Automation & Developer Tools controls the full developer surface:**
  - Workspace Scripts section (workspace scripts, global scripts, and Environment Variables modal trigger).
  - Folder card IDE and Terminal quick-launch buttons (when OFF, folder cards render only the primary Open button).
  - `Default IDE Command` and `Custom Interpreters` (Python and Node.js executable paths) settings, relocated from `General` into the Automation & Developer Tools card inside the `Modules` tab.
  - `Scripts` and `Environment variable keys` checkboxes and secret-scan call in Share Workspaces.
  - Script search results, `/script` filter hint, and `"scripts"` placeholder noun in Spotlight.
- **Tasks controls the checklist surface:**
  - Workspace Tasks section.
  - `Tasks` checkbox in Share Workspaces.
  - Task inclusion during additive `.orionpack` import.

### Settings UI & Expectations
- Settings header expands from three tabs to four: `General`, `Modules`, `AI Search`, `Data`.
- Moving `Default IDE Command` and `Custom Interpreters` out of `General` into the `Modules` tab's Automation card preserves the 500ms debounced path-save behavior, flush on Enter/unmount, and error rollback.
- This is an intentional update to expectation **E5** (previously pinning three Settings tabs with IDE/interpreter inputs on General); `expectations.md` and the Settings characterization tests will be updated to reflect the four-tab layout.

### Database, Backups & `.orionpack` Compatibility
- **No SQLite schema version bump required:** Module toggles live in the existing `app_settings` key-value table under `module.<id>.enabled` keys (**E2** preserved).
- **Personal Backups (`.json`):** Continue exporting and restoring all tables unconditionally (**E1** preserved). Full restore triggers `ensure_module_defaults` afterward so restored v0.7 backups auto-enable Automation when developer data exists, while v0.8 backups keep their saved toggle states.
- **Share Export enforcement:** The export dialog hides disabled-module checkboxes, forces disabled-module export flags to `false` in the options payload, and skips secret scanning when Automation is OFF.
- **Additive Import enforcement (security boundary):**
  - The Rust import planner takes the recipient's enabled-module state and **hard-skips** disabled-module items (`automation_scripts` and `env_var_keys` when Automation is OFF; `tasks` when Tasks is OFF) so disabled-module payloads are never inserted into SQLite.
  - The preview and summary report counts/notices for skipped disabled-module items clearly without offering an inline module-enable toggle.
- **`.orionpack` forward/backward compatibility:**
  - Keeps `packVersion: 1` with `#[serde(default)]` on optional item collections and deliberately avoids rejecting unknown top-level fields, allowing future modules to add optional pack sections without breaking v0.8.

### Search & Spotlight Enforcement
- The Rust `search_all` command checks `Automation` module state on the SQLite connection:
  - When OFF, unscoped keyword search and `/ai` semantic KNN search omit `script` results without modifying `vec_items`.
  - When OFF and the query uses `/script`, `search_all` returns a single inert `notice` result directing the user to `Settings → Modules`.
  - Clicking the inert notice opens the main window (consistent with the existing `/ai` missing-model notice).

## Testing Decisions

### What Makes a Good Test Here
- Tests verify **external behavior through each module's public contract**, never internal component state, CSS class names, or private helper structure.
- Rust contract tests exercise real in-memory/temp SQLite databases, pure import planning, pack codec serialization/deserialization, and command handlers directly.
- Frontend tests interact through accessible roles, labels, and user events (toggling switches, switching tabs, opening dialogs, typing in Spotlight) against mocked IPC boundaries.

### Modules to Be Tested
All seven new and modified modules require automated coverage:

1. **Backend Module State & Upgrade Engine:** Fresh DB defaults (Tasks ON, Automation OFF); v0.7 upgrade auto-detection for each trigger (workspace script, global script, env var, custom Python path, custom Node path, custom non-default IDE); no auto-enable on empty/default v0.7 DB; explicit OFF preserved across re-runs; invalid setting values falling back safely.
2. **Database Init & Personal Backup Restore:** Opening v0–v3 databases runs module defaults cleanly without losing data; restoring a v0.7 Personal Backup with scripts/env vars auto-enables Automation; restoring a v0.8 Personal Backup preserves explicit toggle values; Personal Backup still exports all tables when modules are OFF.
3. **Search & Spotlight Backend:** Unscoped keyword search and `/ai` semantic search omit scripts when Automation is OFF and immediately include them again when re-enabled (verifying `vec_items` is untouched); explicit `/script` returns an inert notice when Automation is OFF and normal results when ON.
4. **Workspace Pack Codec & Additive Import Planner:**
   - Hard-skipping scripts and env var keys when Automation is OFF (zero rows written to SQLite, skipped items/reasons reported in summary).
   - Hard-skipping tasks when Tasks is OFF.
   - Committed v0.7 `.orionpack` fixture imports cleanly in v0.8.
   - Forward-compatibility test: a `packVersion: 1` pack containing unknown future module fields deserializes and imports cleanly in v0.8.
5. **Frontend Module Registry & Cross-Window Sync:** Default resolution from empty settings, parsing explicit `"true"`/`"false"`, graceful fallback on malformed values, toggle persistence with rollback on IPC failure, and cross-window sync event emission.
6. **Settings Shell & `Modules` Tab:** Four-tab navigation (`General`, `Modules`, `AI Search`, `Data`); General tab no longer renders IDE/Interpreter inputs; Modules tab renders cards with toggles; enabling Automation reveals IDE & Custom Interpreter inputs with 500ms debounced save, Enter/unmount flush, and error rollback; disabling hides them without clearing stored values.
7. **Module-Aware UIs (Workspace, Share Export, Import Pack, Spotlight):**
   - Workspace view: hides/shows Tasks section, Scripts/EnvVars section, and folder IDE/Terminal buttons based on module flags while keeping Focus Timer and Open button intact.
   - Share Export dialog: hides disabled-module checkboxes, hides the Include fieldset when all optional modules are OFF, forces disabled flags to `false`, and skips secret scanning when Automation is OFF.
   - Import Pack dialog: displays calm skipped-module notice when a pack contains items for an OFF module (with no inline enable toggle) and renders accurate skipped summary.
   - Spotlight: updates placeholder and filter tip dynamically when Automation is OFF vs. ON and syncs across window focus / module-change events.

### Prior Art in the Codebase
- Rust contract tests follow the existing database, backup, commands, and workspace-pack contract test suites (including committed JSON fixtures for cross-version compatibility).
- Frontend tests follow the existing Settings characterization tests, ResourcesPanel, ShareExportDialog, ImportPackDialog, and Spotlight Vitest + React Testing Library suites.

## Out of Scope

- **Obsidian Bridge & Constellation Graph:** `obsidian://` deep links, Markdown MOC export, and spatial Graph View (future opt-in module; v0.8 only lays the registry and `.orionpack` extensibility foundation).
- **Local AI / MCP Desktop Controller:** Local permission-gated MCP server and AI desktop launcher integration (future opt-in module).
- **Making Focus Timer toggleable:** Focus Timer remains always-on Core alongside Workspaces and Resources.
- **Dynamic or third-party runtime plugin loading:** Modules are statically registered first-party features to keep Orion lightweight, fast, and auditable.
- **Inline module enabling during `.orionpack` import:** Disabled-module items are hard-skipped; users deliberately enable modules in `Settings → Modules` and re-import.
- **New first-run onboarding wizard or promotional banners:** Fresh installs remain completely quiet.

## Further Notes

- **Expectations update:** Before or as part of implementing the `Modules` tab, update expectation **E5** in the project's expectations document from three Settings tabs (`General`, `AI Search`, `Data`) to four (`General`, `Modules`, `AI Search`, `Data`), noting the relocation of Default IDE Command and Custom Interpreters into the Automation & Developer Tools module card.
- **Future module extensibility checklist:** When future modules (Obsidian/Graph, MCP Controller) are introduced, they should plug into the same `module.<id>.enabled` settings namespace, static frontend/backend module registries, `Settings → Modules` card list, and additive `#[serde(default)]` `.orionpack` sections without breaking v0.8 packs or requiring a new Settings architecture.
- **Open questions:** None — all design branches were resolved prior to authoring this PRD.
