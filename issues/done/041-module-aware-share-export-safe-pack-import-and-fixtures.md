# 041: Module-aware Share Export, safe .orionpack hard-skip import, and v0.7/forward-compat fixtures

- **Parent PRD:** `issues/prd-v0.8-modular-workspace.md`
- **Type:** AFK
- **Blocked by:** `issues/038-modular-workspace-foundation-and-modules-tab.md`

## What to build

Enforce module boundaries end-to-end across `.orionpack` workspace sharing (export and additive import) and pin cross-version `.orionpack` compatibility:

1. **Module-aware Share Export:** Update `ShareExportDialog` to read enabled-module state:
   - Hide `Scripts` and `Environment variable keys` when `Automation & Developer Tools` is OFF, and skip calling `scanPackExport` entirely.
   - Hide `Tasks` when `Tasks` is OFF.
   - Omit the entire `Include` fieldset cleanly when both optional modules are OFF (no empty heading or dead whitespace).
   - Force disabled-module flags (`includeScripts`, `includeEnvKeys`, `includeTasks`) to `false` in the export payload so disabled-module data is never silently exported.
2. **Safe Hard-Skip Additive Import (Rust + UI):**
   - Update the Rust import planner and `import_workspace_pack` command to read the recipient's enabled-module state from SQLite and **hard-skip** disabled-module items (`automation_scripts` and `env_var_keys` when Automation is OFF; `tasks` when Tasks is OFF) so untrusted packs can never silently write scripts or disabled-module data into SQLite.
   - Record skipped counts/reasons clearly in the import summary.
   - In `ImportPackDialog`, when the preview contains items belonging to a disabled module, show a calm informational notice explaining how many items will be skipped because that module is off and how to enable it in `Settings → Modules` and re-import — with **no** one-click inline module-enable toggle.
3. **v0.7 & Forward-Compatibility Contract Tests:**
   - Commit a frozen v0.7 `.orionpack` fixture and verify it previews and imports cleanly in v0.8.
   - Add a forward-compatibility contract test verifying that a `packVersion: 1` pack containing unknown future module fields (e.g., future Obsidian/Graph/MCP sections) deserializes and imports cleanly in v0.8 without error.

See the PRD's **Implementation Decisions (Database, Backups & `.orionpack` Compatibility)** and **Testing Decisions** sections.

## Acceptance criteria

- [x] `ShareExportDialog` hides `Scripts` and `Environment variable keys` when Automation is OFF, hides `Tasks` when Tasks is OFF, omits the `Include` section entirely when both are OFF, forces disabled flags to `false`, and skips `scanPackExport` when Automation is OFF.
- [x] When both modules are ON, `ShareExportDialog` behaves identically to v0.7 (all three checkboxes + script secret-scan warnings).
- [x] Rust `import_workspace_pack` hard-skips scripts and env var keys when Automation is OFF and hard-skips tasks when Tasks is OFF (zero rows written to SQLite for disabled modules), reporting skipped counts/reasons in the summary.
- [x] `ImportPackDialog` displays a calm informational notice when a pack contains items for a disabled module (pointing to `Settings → Modules` to enable and re-import, with no inline enable toggle) and shows accurate skipped counts in the post-import summary.
- [x] A committed frozen v0.7 `.orionpack` fixture previews and imports cleanly in v0.8, and a `packVersion: 1` pack with unknown future top-level module fields deserializes and imports cleanly in v0.8.
- [x] Rust contract tests and Vitest tests (`ShareExportDialog`, `ImportPackDialog`) cover all new behaviors.
- [x] `tsc`, `vitest`, `cargo test --lib`, and `cargo clippy -- -D warnings` all pass.
- [x] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(041)` in the code wherever it lives in code.

## Compromises allowed

None planned.

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(041)` comment, where 041 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## Compromises to resolve

- [x] [skipped] Share Export dialog and `.orionpack` import planner do not yet hide or hard-skip disabled modules → Share Export hides/forces-off disabled modules, Rust import hard-skips disabled modules with UI notice, and v0.7/forward-compat fixtures are pinned (from `issues/038-modular-workspace-foundation-and-modules-tab.md`)

Before starting, check `issues/compromises.md` for open entries owned by this issue, including any added while earlier issues were implemented, and search the code for their `COMPROMISE(` markers. This issue isn't done until each one is resolved: replaced with the intended design, or kept by an explicit user decision. Then its markers are removed and its register entry is updated.

## User stories addressed

- User story 21: As a user with Automation & Developer Tools OFF opening "Share workspaces as a pack", I want the Scripts and Environment variable keys checkboxes to be hidden and never silently exported, so that I see only options relevant to my active modules and cannot accidentally leak hidden scripts.
- User story 22: As a user with Automation & Developer Tools OFF exporting a pack, I want Orion to skip script secret scanning entirely, so that hidden scripts never trigger confusing warnings for data that is not being exported.
- User story 23: As a user with Tasks OFF opening "Share workspaces as a pack", I want the Tasks checkbox to be hidden and tasks never silently exported, so that disabled-module data stays out of shared packs.
- User story 24: As a user with both Tasks and Automation & Developer Tools OFF opening "Share workspaces as a pack", I want the entire Include section to be cleanly omitted (leaving Workspaces, Local folders & files, and Security), so that there is no empty heading or dead whitespace.
- User story 25: As a user with both Tasks and Automation & Developer Tools ON, I want all three Include checkboxes (Scripts, Environment variable keys, Tasks) and script secret-scan warnings to work just as they did in v0.7.
- User story 26: As an everyday user with Automation & Developer Tools OFF importing a `.orionpack` that contains scripts or environment variable keys, I want Orion to hard-skip all scripts and environment variable keys during import (never writing them to SQLite), so that untrusted packs cannot silently inject scripts into my database.
- User story 27: As a recipient importing a `.orionpack` that contains items for a disabled module (Automation & Developer Tools or Tasks), I want the Import Preview dialog to show a calm informational notice stating how many items will be skipped because that module is off and explaining how to enable it in Settings → Modules and re-import, so that I am never surprised by missing items.
- User story 28: As a recipient importing a `.orionpack` when a module is OFF, I want no one-click inline toggle in the import dialog that could rush me into enabling Automation from an untrusted pack, so that enabling script execution remains a deliberate choice in Settings → Modules.
- User story 29: As a recipient viewing the post-import summary after importing a pack with disabled-module items, I want the summary to accurately reflect that zero items were added for the disabled module and note that they were skipped because the module is off, so that the outcome is completely transparent.
- User story 30: As a user importing a `.orionpack` exported by Orion v0.7, I want it to preview and import cleanly in v0.8 without format errors, so that older shared packs remain usable.
- User story 31: As a user on Orion v0.8 importing a `.orionpack` exported by a future Orion release (which still uses `packVersion: 1` and adds optional fields for future modules), I want Orion v0.8 to ignore the unknown future fields gracefully and import the supported workspace data cleanly, so that packs remain forward-compatible.
