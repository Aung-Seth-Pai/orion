# System map: Orion

Map of commit: `f5ac8210cfe1` · 2026-12-28 · maintained by /qa-plan, checked by check_map.py

## Overview

Orion is a local-first desktop workspace launcher and focus timer for Windows and macOS, built on Tauri v2 (React/TypeScript frontend + Rust/SQLite backend). It runs three webview windows (`main`, `spotlight`, `alert`) under a strict Content Security Policy, backed by a tray icon and a global shortcut. All user data lives in a single local SQLite database (`data.db`, including `sqlite-vec` embeddings) in the OS app data directory, with optional password-encrypted JSON backups and privacy-safe `.orionpack` workspace packs written from Rust, and locally cached MiniLM weights. Release packaging is driven by GitHub Actions plus two stdlib Python CLIs in `scripts/`.

## How it connects

```mermaid
flowchart LR
  user([User]) --> frontend-shell
  frontend-shell --> workspace-ui
  frontend-shell --> settings-and-overlays
  workspace-ui --> ipc-api
  settings-and-overlays --> ipc-api
  workspace-ui --> frontend-utils
  settings-and-overlays --> frontend-utils
  ipc-api -->|Tauri invoke| app-runtime
  ipc-api -->|Tauri invoke| commands-facade
  commands-facade --> commands-workspaces
  commands-facade --> commands-resources
  commands-facade --> commands-scripts
  commands-facade --> commands-search
  commands-facade --> commands-timers
  commands-facade --> commands-backup
  commands-facade --> workspace-packs
  workspace-packs --> db
  workspace-packs --> crypto
  workspace-packs --> platform
  workspace-packs --> commands-search
  commands-backup --> workspace-packs
  commands-search --> workspace-packs
  commands-resources --> workspace-packs
  app-runtime --> db
  app-runtime --> platform
  commands-workspaces --> db
  commands-workspaces --> commands-search
  commands-resources --> db
  commands-resources --> platform
  commands-resources --> commands-search
  commands-scripts --> db
  commands-scripts --> platform
  commands-scripts --> commands-search
  commands-search --> db
  commands-search --> ai
  commands-timers --> db
  commands-backup --> db
  commands-backup --> crypto
  commands-backup --> platform
  commands-backup --> app-runtime
  db --> sqlite[(data.db)]
  ai --> model[(MiniLM cache)]
  workspace-packs --> pack[(.orionpack file)]
  ci([GitHub Actions]) --> release-tooling
```

Frontend code never writes to the filesystem directly (wildcard `plugin-fs` write grants are removed); it uses only Tauri plugins (`plugin-dialog` for confirm prompts, `plugin-clipboard-manager`, `plugin-notification`, `plugin-updater`) and typed Rust commands. Every OS-specific Rust call goes through `platform`. `commands-search`, `commands-resources` and `commands-backup` lean on `workspace-packs` only for its pure rules (unlinked detection, pack classification); `release-tooling` never runs inside the app.

## User story paths

- **US1 Manage workspaces & resources:** `workspace-ui` → `ipc-api` → `commands-facade` → `commands-workspaces` / `commands-resources` validates & persists via `db` → background embedding via `commands-search` + `ai`
- **US2 Launch resource or run script:** `workspace-ui` or `Spotlight` → `ipc-api` → `commands-resources` / `commands-scripts` loads record & env vars from `db` → `platform` launches browser (`ShellExecuteExW` on Windows), file manager, terminal, IDE (`PATHEXT` + isolated `.cmd` shim), or script interpreter
- **US3 Focus timer & alert:** `frontend-shell` ticks per-workspace timers → `commands-timers` logs session to `db` → `app-runtime` shows frameless `alert` window & fires native toast
- **US4 Global quick search:** OS hotkey → `app-runtime` shows `Spotlight` → `ipc-api` → `commands-search` runs scoped SQL or `/ai` vector KNN via `ai` + `db`
- **US5 Encrypted backup export/import:** `settings-and-overlays` (`DataSettingsTab`) collects password → `ipc-api` → `commands-backup` opens Rust save dialog, encrypts/decrypts via `crypto`, and writes file or runs atomic SQLite replacement in `db`
- **US6 Mask workspace secrets:** `workspace-ui` (`EnvVarsModal`) fetches vars via `ipc-api` → `commands-workspaces`, masks stored values by default, and toggles visibility per row
- **v0.7 US1–9 Spotlight quick-open:** `Spotlight` empty/whitespace Enter → `ipc-api` `show_main` → `app-runtime` (`focus_main` in `tray.rs`: unminimize/show/focus) → Spotlight hides
- **v0.7 US10–25 Global default browser:** `GeneralSettingsTab` writes `default_browser` via `commands-backup` settings → `launch_resource` in `commands-resources` asks `browser_resolver` → `platform` launches; global browser not found → retry OS default + `orion-browser-fallback` event → `frontend-shell` caution toast
- **v0.7 US26–48 Share export:** workspace header share icon or `DataSettingsTab` → `ShareExportDialog` (`scan_pack_export` warnings) → `export_pack_to_file` in `workspace-packs` builds the pack (optionally encrypted via `crypto`), then opens the Rust save dialog and writes atomically
- **v0.7 US29–31, 49–75 Additive import:** `DataSettingsTab` file input → `ImportPackDialog` → `preview_workspace_pack` (read-only) → `import_workspace_pack` plans + applies in one SQLite transaction → background embedding via `commands-search` → `frontend-shell` reloads and selects the first imported workspace. Restore of a pack is refused in `commands-backup`
- **v0.7 US76–82 Unlinked items:** `workspace-ui` (`ResourcesPanel`) uses `frontend-utils` `isUnlinkedResource` to dim and disable → *Link local path…* → `link_resource_local_path` native picker in `commands-resources`; `commands-search` routes unlinked hits to `open_workspace`
- **v0.8 US1–17 Modular workspace & Settings → Modules:** `db` (`modules.rs`) resolves unset module defaults on startup (Tasks ON, Automation OFF, auto-enabling Automation when legacy scripts/env vars/custom IDE/interpreters exist) → `frontend-shell` hydrates `frontend-utils` (`modules.ts`) → `settings-and-overlays` (`ModulesSettingsTab`) toggles modules and hosts inline Automation settings (IDE/Interpreters) → `workspace-ui` (`ResourcesPanel`) dynamically hides/shows Tasks, Scripts/EnvVars, and folder IDE/Terminal buttons
- **v0.8 US18–20 Personal Backup & v0.7 restore:** `commands-backup` exports all tables including `app_settings` even when modules are OFF; full restore runs `ensure_module_defaults` in `db` (`modules.rs`) and `frontend-shell` re-hydrates module state + broadcasts `orion-modules-changed`
- **v0.8 US21–31 Module-aware Share & safe `.orionpack` import:** `settings-and-overlays` (`ShareExportDialog`) hides/forces-off disabled modules and skips secret scanning when Automation is OFF; `workspace-packs` (`import_planner`) hard-skips disabled-module scripts/env vars/tasks in Rust while `ImportPackDialog` shows a calm skipped-module notice (no inline toggle); `packVersion: 1` stays compatible with frozen v0.7 packs and future unknown fields
- **v0.8 US14, 32–35 Module-aware Spotlight & cross-window sync:** `commands-search` checks `Automation` state in SQLite (omitting scripts from unscoped keyword and `/ai` semantic search while keeping `vec_items` intact, returning an inert `Settings → Modules` notice on explicit `/script`); `Spotlight` derives placeholder/filter hints from `frontend-utils` (`modules.ts`) and syncs live via `orion-modules-changed` and window focus

## Modules

### app-runtime: Tauri lifecycle, windows, tray, global shortcut, CSP, and timer alert

**Files:** `src-tauri/src/lib.rs`, `src-tauri/src/main.rs`, `src-tauri/build.rs`, `src-tauri/src/tray.rs`, `src-tauri/src/alert.rs`

**Contract**
- enforces a non-null strict CSP (`script-src 'self'`, no `unsafe-eval`, no remote origins, Tauri IPC `ipc:` / `http://ipc.localhost` allowed) and grants zero wildcard filesystem write permissions (`src-tauri/tests/security_config.rs::tauri_conf_enforces_non_null_strict_csp_without_remote_scripts_or_unsafe_eval`, `src-tauri/tests/security_config.rs::capabilities_contain_no_wildcard_filesystem_write_grants`)
- enforces single instance, initializes SQLite before building `main`, `spotlight`, and `alert` windows, registers all 50 IPC commands (45 + 5 v0.7 pack/relink commands), manages the per-session `BrowserFallbackTracker`, and hides `main` to tray on close: unverified
- `focus_main` (behind `show_main`) unminimizes, shows and focuses `main` from tray-hidden, minimized or background states: unverified
- registers the stored Spotlight shortcut at startup and falls back to the platform default if registration fails: unverified
- `show_timer_alert` rejects text >200 chars, parks the frameless `alert` window in the platform notification corner without stealing focus, and stores `PendingAlert` so mount never misses an event: unverified

**Side effects:** registers OS global shortcut and system tray icon, reads/writes app logs, migrates legacy `com.orion.cockpit` DB files on first run, mutates window visibility/position
**Depends on:** db, platform, commands-facade · **Used by:** ipc-api (entry point), commands-backup
**Not covered by tests:** real-desktop CSP visual rendering across 3 windows/4 themes, startup races, tray hide/restore, alert corner placement, `focus_main` from each window state
**If it breaks:** app quits instead of hiding to tray or hangs at launch → `lib.rs`; hotkey dead or empty-Enter leaves `main` hidden/behind → `tray.rs`; timer alert blank or off-screen → `alert.rs`

### commands-facade: thin IPC facade re-exporting all backend commands and shared models

**Files:** `src-tauri/src/commands/mod.rs`, `src-tauri/src/models.rs`

**Contract**
- publicly re-exports all 44 original `#[tauri::command]` handlers plus `export_backup_to_file` from the six domain modules with unchanged names and `camelCase` JSON shapes (`src-tauri/tests/commands_contract.rs::all_44_backend_ipc_commands_remain_exported_on_commands_module`, `src-tauri/tests/security_config.rs::rust_backup_save_writes_plain_and_encrypted_files_and_leaves_disk_untouched_on_error`)
- re-exports the five v0.7 commands (`export_pack_to_file`, `scan_pack_export`, `preview_workspace_pack`, `import_workspace_pack`, `link_resource_local_path`) with camelCase inputs/outputs (`src-tauri/tests/commands_contract.rs::export_pack_to_file_command_and_camel_case_options_contract`, `src-tauri/tests/commands_contract.rs::scan_pack_export_command_and_camel_case_warning_contract`, `src-tauri/tests/commands_contract.rs::preview_and_import_workspace_pack_commands_and_camel_case_contract`, `src-tauri/tests/commands_contract.rs::link_resource_local_path_command_and_camel_case_contract`)
- `get_platform_info` reports the host OS, runnable/storable script types, browsers, labels, path separator, and default shortcut in `camelCase` (`src-tauri/tests/platform_contract.rs::runnable_script_types_are_a_subset_of_storable_types_and_match_platform_info`, `src-tauri/tests/commands_contract.rs::backup_export_inspect_import_and_platform_info_camel_case_contracts`)
- `open_log_folder` creates the app log directory if missing and reveals it in the OS file manager: unverified

**Side effects:** creates app log directory and invokes OS file manager via `platform`
**Depends on:** commands-workspaces, commands-resources, commands-scripts, commands-search, commands-timers, commands-backup, workspace-packs, platform · **Used by:** app-runtime, ipc-api
**Not covered by tests:** `open_log_folder` OS invocation
**If it breaks:** missing IPC command or JSON field mismatch with TypeScript → `commands/mod.rs` or `models.rs`

### commands-workspaces: workspaces, tasks, env vars CRUD, and manual drag-reorder engine

**Files:** `src-tauri/src/commands/workspaces.rs`

**Contract**
- validates and executes workspace CRUD, rejects empty/overlong names, atomically validates full-list drag reorders, and cascades deletes to child rows and `vec_items` (`src-tauri/tests/commands_contract.rs::workspaces_crud_reorder_cascade_and_camel_case_contract`)
- manages task CRUD with title bounds (1..120 chars) and orders incomplete tasks ahead of completed ones (`src-tauri/tests/commands_contract.rs::tasks_crud_toggling_ordering_and_camel_case_contract`)
- upserts, lists alphabetically (case-insensitive), and deletes workspace env vars while enforcing key/value syntax and length bounds (`src-tauri/tests/commands_contract.rs::env_vars_upsert_validation_delete_and_camel_case_contract`)

**Side effects:** reads/writes SQLite via `db`, deletes/queues background vector embeddings via `commands-search`
**Depends on:** db, commands-search · **Used by:** commands-facade, commands-backup
**Not covered by tests:** concurrent drag-reorder races; background indexing task errors
**If it breaks:** workspace/task/env-var CRUD, reorder, or cascade delete errors → `commands/workspaces.rs`

### commands-resources: resource CRUD, path normalization, duplicate suggestions, and launching

**Files:** `src-tauri/src/commands/resources.rs`, `src-tauri/src/browser_resolver.rs`

**Contract**
- validates link/folder CRUD, normalizes host-native local file paths to `file://` URLs while keeping folders native and rejecting directories as links, and supports scoped reorder and vector cleanup (`src-tauri/tests/commands_contract.rs::resources_crud_validation_normalization_suggestions_reorder_and_camel_case_contract`, `src-tauri/tests/platform_contract.rs::native_path_normalization_converts_local_files_preserves_urls_and_rejects_directories_as_links`)
- detects exact duplicates across workspaces through path normalization and suggests keyword matches by title or target (`src-tauri/tests/commands_contract.rs::resources_crud_validation_normalization_suggestions_reorder_and_camel_case_contract`)
- stores cross-platform preferred browsers verbatim and falls back to `"default"` when unavailable on the current OS (`src-tauri/tests/platform_contract.rs::unavailable_preferred_browsers_remain_storable_and_fall_back_to_system_default`)
- `browser_resolver` decides each link launch: an explicit resource browser wins (profile honoured only then); `system` means OS default; `default` follows the global `default_browser` for http(s) only while `file://` uses the OS handler; a browser this OS can't launch falls back to OS default, flagged as a fallback only when it came from the global setting: unverified (inline unit tests in `browser_resolver.rs`)
- when a global-sourced browser is not found, `launch_resource` retries with the OS default and emits `orion-browser-fallback` once per app session per browser; an explicit per-link browser that is not found returns the "not found" error unchanged: unverified (inline unit tests in `commands/resources.rs`)
- `link_resource_local_path` chooses native folder vs. file picker by resource type, returns `None` on cancel without mutating, and normalizes chosen paths through `update_resource_in_conn` (`src-tauri/tests/commands_contract.rs::link_resource_local_path_command_and_camel_case_contract`)
- `launch_resource` restricts links to `http://`, `https://`, or `file://` without `"` or NUL, refuses unlinked local items, and launches folders in file manager, terminal, or configured IDE via `platform`: unverified

**Side effects:** reads/writes SQLite via `db`, queues vector indexing via `commands-search`, spawns external browsers/file managers/terminals/IDEs via `platform`, opens native folder/file picker, emits `orion-browser-fallback` Tauri event
**Depends on:** db, platform, commands-search, workspace-packs · **Used by:** commands-facade, commands-backup
**Not covered by tests:** end-to-end `launch_resource` process spawning (real browser selection, fallback with a truly uninstalled browser); live native picker parenting; semantic suggestion ranking with real MiniLM vectors
**If it breaks:** bad URL normalization or missing suggestions → `commands/resources.rs`; link opens in the wrong browser → `browser_resolver.rs`; fallback toast missing or repeated → `BrowserFallbackTracker` in `commands/resources.rs`; browser/IDE fails to open → `platform`

### commands-scripts: automation script CRUD and sandboxed script runner

**Files:** `src-tauri/src/commands/scripts.rs`

**Contract**
- creates workspace or global scripts only for host-runnable types, allows editing any storable cross-platform type while rejecting unknown types, and reorders workspace/global lists independently (`src-tauri/tests/commands_contract.rs::scripts_crud_validation_cross_platform_edit_reorder_and_camel_case_contract`)
- `execute_script` rejects unrunnable script types with an OS explanation, writes a UUID temp file, injects workspace env vars (plus `WSLENV` for WSL), enforces a timeout and 64 KB UTF-8-safe output cap, and removes the temp file afterwards: unverified

**Side effects:** reads/writes SQLite via `db`, writes/deletes temp script files in OS temp dir, spawns OS script interpreters via `platform`, queues vector indexing via `commands-search`
**Depends on:** db, platform, commands-search · **Used by:** commands-facade, commands-backup
**Not covered by tests:** live `execute_script` process spawning, timeout killing, and temp-file cleanup on crash (64 KB cap and validation have inline unit tests only)
**If it breaks:** script won't save/reorder → `commands/scripts.rs`; wrong interpreter or WSL path translation → `platform`

### commands-search: scoped keyword search, `/ai` semantic search, and vector indexing

**Files:** `src-tauri/src/commands/search.rs`

**Contract**
- runs case-insensitive scoped keyword search (`/ws`, `/link`, `/folder`, `/script`), escapes LIKE wildcards (`%`), rejects queries >100 chars, returns an inert missing-model notice for `/ai` when no model is downloaded, and reports `AiStatus` counts (`src-tauri/tests/commands_contract.rs::scoped_keyword_search_ai_status_and_camel_case_contract`)
- routes unlinked local resources (portable stubs and cross-OS foreign paths) to `open_workspace` targeting their owning workspace in both keyword and semantic search, restoring `launch_resource` once relinked (`src-tauri/tests/commands_contract.rs::unlinked_resources_route_to_open_workspace_in_keyword_and_semantic_search`)
- enforces `Automation` module visibility in keyword and `/ai` semantic search: omits scripts when Automation is OFF without deleting `vec_items`, returns a single inert `Settings → Modules` notice on explicit `/script` queries, and immediately restores script hits when re-enabled (`src-tauri/tests/modules_contract.rs::search_keyword_omits_scripts_when_automation_is_off_and_restores_when_on`, `src-tauri/tests/modules_contract.rs::search_script_scope_returns_inert_notice_when_automation_is_off_and_results_when_on`, `src-tauri/tests/modules_contract.rs::search_semantic_omits_scripts_without_deleting_vectors_and_restores_immediately_when_on`)
- embeds items in the background on create/update, reindexes the whole database on `reindex_all`, queries 384-dim KNN for `/ai`, and clears `vec_items` when removing the AI model: unverified

**Side effects:** reads/writes SQLite (`vec_items`) via `db`, triggers model download/inference/deletion via `ai`, spawns background Tokio tasks
**Depends on:** db, ai, workspace-packs · **Used by:** commands-facade, commands-workspaces, commands-resources, commands-scripts, commands-backup, workspace-packs
**Not covered by tests:** live MiniLM embedding + `/ai` semantic KNN integration tests (inline semantic tests are `#[ignore]`d)
**If it breaks:** keyword search misses items or breaks escaping → `commands/search.rs`; `/ai` download/inference fails → `ai`

### commands-timers: focus timer session logging, totals, reset, and native notifications

**Files:** `src-tauri/src/commands/timers.rs`

**Contract**
- logs stopwatch and Pomodoro sessions (enforcing 1s..24h bounds and valid workspace), computes matching per-workspace and batched totals (0 for untimed workspaces), and resets accumulated time via `timer_reset_at` without deleting history rows (`src-tauri/tests/commands_contract.rs::timers_logging_totals_reset_and_camel_case_contract`)
- `notify_timer_complete` writes a cached notification icon PNG into app cache and dispatches an OS native notification: unverified

**Side effects:** reads/writes SQLite via `db`, writes cached icon file in app cache dir, dispatches OS notifications via `tauri-plugin-notification`
**Depends on:** db · **Used by:** commands-facade
**Not covered by tests:** OS native toast dispatch and icon caching in `notify_timer_complete`
**If it breaks:** timer totals wrong or reset deletes history → `commands/timers.rs`; missing native toast → `notify_timer_complete` or OS notification settings

### commands-backup: encrypted/plain backups, Rust file saving, settings, shortcut, and autostart

**Files:** `src-tauri/src/commands/backup.rs`

**Contract**
- exports and atomically imports encrypted (AES-256-GCM + Argon2id) and plaintext v1/v2 backups across all tables (including `app_settings` even when modules are OFF), prunes orphaned rows, clears `vec_items`, preserves cross-platform scripts verbatim with unrunnable summary, runs `ensure_module_defaults` after restore so v0.7 developer backups auto-enable Automation while v0.8 backups preserve explicit toggles, and leaves stored data and module settings untouched on wrong password or damaged input (`src-tauri/tests/backup_contract.rs::encrypted_backup_round_trips_full_database_with_aes_256_gcm_and_argon2id`, `src-tauri/tests/backup_contract.rs::wrong_password_and_damaged_backups_fail_before_touching_stored_data`, `src-tauri/tests/backup_contract.rs::accepts_plaintext_v1_backup_with_omitted_optional_fields_and_prunes_orphans`, `src-tauri/tests/backup_contract.rs::accepts_plaintext_v2_backup_and_round_trips_all_tables`, `src-tauri/tests/platform_contract.rs::cross_platform_scripts_are_stored_verbatim_on_import_and_reported_as_unrunnable`, `src-tauri/tests/modules_contract.rs::personal_backup_export_captures_all_tables_and_module_settings_when_modules_are_off`, `src-tauri/tests/modules_contract.rs::restoring_v07_backup_with_developer_data_auto_enables_automation`, `src-tauri/tests/modules_contract.rs::restoring_v07_backup_without_developer_data_sets_automation_off`, `src-tauri/tests/modules_contract.rs::restoring_v08_backup_preserves_explicit_module_toggles_verbatim`, `src-tauri/tests/modules_contract.rs::failed_backup_restore_leaves_existing_module_settings_untouched`)
- writes plaintext and encrypted backup files directly from Rust (`export_backup_to_file` / `write_backup_to_path`) and leaves disk untouched on validation/crypto errors (`src-tauri/tests/security_config.rs::rust_backup_save_writes_plain_and_encrypted_files_and_leaves_disk_untouched_on_error`)
- reads/writes `app_settings` with key/value length bounds and resolves stored Spotlight shortcut with platform fallback (`src-tauri/tests/commands_contract.rs::settings_read_write_validation_and_spotlight_shortcut_contract`)
- Restore classifies the file first and refuses plaintext or encrypted `.orionpack` files with guidance to use *Import shared pack…*, leaving the database untouched (`src-tauri/tests/pack_contract.rs::full_backup_restore_refuses_plaintext_and_encrypted_packs_with_guidance_without_touching_db`)
- `set_spotlight_shortcut` restores the previous OS hotkey if registration fails; `toggle_autostart` / `launch_on_startup` updates OS autolaunch: unverified

**Side effects:** atomic SQLite transactions via `db`, native save dialog + filesystem write, OS autostart registration, global shortcut registration via `app-runtime`
**Depends on:** db, crypto, platform, app-runtime, commands-workspaces, commands-resources, commands-scripts, commands-search, workspace-packs · **Used by:** commands-facade
**Not covered by tests:** live native save dialog cancellation, OS autostart registration, live hotkey conflict rollback
**If it breaks:** backup save/import fails → `commands/backup.rs` or `crypto`; hotkey or autostart fails → `commands/backup.rs` or `tray.rs`

### workspace-packs: path portability, secret scanning, .orionpack codec, additive import planner, and pack IPC commands

**Files:** `src-tauri/src/path_portability.rs`, `src-tauri/src/secret_scanner.rs`, `src-tauri/src/pack_codec.rs`, `src-tauri/src/import_planner.rs`, `src-tauri/src/commands/packs.rs`

**Contract**
- builds privacy-safe camelCase `.orionpack` payloads omitting top-level `version`, timer logs, global scripts, browser profiles, and env var values; classifies packs, full v1/v2 backups, encrypted envelopes, unsupported versions, malformed JSON, and oversize payloads; and ensures destructive full-backup Restore refuses packs with guidance without touching the DB (`src-tauri/tests/pack_contract.rs::pack_schema_uses_camel_case_omits_version_and_enforces_all_privacy_defaults`, `src-tauri/tests/pack_contract.rs::pack_respects_tasks_scripts_env_keys_and_local_path_modes`, `src-tauri/tests/pack_contract.rs::v06_safety_full_backup_restore_rejects_pack_without_touching_database`, `src-tauri/tests/pack_contract.rs::classify_file_distinguishes_packs_backups_encrypted_unsupported_malformed_and_oversize`, `src-tauri/tests/pack_contract.rs::full_backup_restore_refuses_plaintext_and_encrypted_packs_with_guidance_without_touching_db`)
- suggests `.orionpack` filenames from workspace selection, supports optional AES-256-GCM/Argon2id pack encryption with wrong-password rejection, exports `export_pack_to_file` with camelCase options, and writes atomically leaving existing files untouched on error (`src-tauri/tests/pack_contract.rs::suggested_pack_filename_slugifies_single_workspace_and_uses_generic_name_for_multi_select`, `src-tauri/tests/pack_contract.rs::write_pack_to_path_writes_valid_pack_and_leaves_existing_file_untouched_on_error`, `src-tauri/tests/pack_contract.rs::encrypted_pack_round_trips_with_aes_256_gcm_argon2id_and_rejects_wrong_password`, `src-tauri/tests/commands_contract.rs::export_pack_to_file_command_and_camel_case_options_contract`)
- scans selected workspace scripts via `scan_pack_export` for home paths, usernames, and exact env var values (>=4 chars) without echoing secrets or altering exported script content (`src-tauri/tests/commands_contract.rs::scan_pack_export_command_and_camel_case_warning_contract`, `src-tauri/tests/pack_contract.rs::scripts_are_exported_verbatim_even_when_triggering_secret_scan_warnings`)
- previews packs and full personal backups read-only via `preview_workspace_pack` (up-front `needsPassword` detection, trimmed case-insensitive conflicts, item counts, script list), applies additive imports atomically via `import_workspace_pack` with `merge` (default, deduplicating resources/stubs, scripts, env vars keeping existing values, and tasks while preserving workspace style and appending sort orders), `copy` (lowest free numeric suffix), and `skip`, plus encrypted unsealing and additive full-backup import retaining env var values, and queues newly imported workspaces, resources, and scripts for background semantic embedding (`src-tauri/tests/pack_contract.rs::preview_detects_case_insensitive_trimmed_conflicts_item_counts_and_scripts_list`, `src-tauri/tests/pack_contract.rs::additive_import_validates_rows_skips_invalid_items_preserves_unknown_scripts_mints_fresh_ids_and_appends_sort_order`, `src-tauri/tests/pack_contract.rs::additive_import_rolls_back_atomically_on_forced_database_failure`, `src-tauri/tests/pack_contract.rs::merge_deduplicates_all_item_kinds_and_stubs_preserves_existing_data_and_appends_sort_order`, `src-tauri/tests/pack_contract.rs::copy_mode_assigns_lowest_free_numeric_suffix_case_insensitively_and_appends_workspace`, `src-tauri/tests/pack_contract.rs::encrypted_pack_and_encrypted_backup_prompt_for_password_reject_wrong_password_and_import_cleanly`, `src-tauri/tests/pack_contract.rs::additive_full_backup_import_retains_env_values_and_preserves_existing_values_on_merge`, `src-tauri/tests/pack_contract.rs::pack_import_collects_and_indexes_imported_workspaces_resources_and_scripts_for_semantic_search`, `src-tauri/tests/commands_contract.rs::preview_and_import_workspace_pack_commands_and_camel_case_contract`, `src-tauri/tests/commands_contract.rs::pack_import_conflict_action_merge_copy_and_full_backup_camel_case_contract`)

- hard-skips disabled-module items (`automation_scripts` and `env_var_keys` when Automation is OFF; `tasks` when Tasks is OFF) during additive pack import with zero rows written to SQLite and clear skip reasons, and maintains `packVersion: 1` compatibility with frozen v0.7 `.orionpack` files and future unknown top-level/workspace fields (`src-tauri/tests/pack_contract.rs::import_hard_skips_scripts_and_env_vars_when_automation_is_off`, `src-tauri/tests/pack_contract.rs::import_hard_skips_tasks_when_tasks_module_is_off`, `src-tauri/tests/pack_contract.rs::frozen_v07_orionpack_fixture_previews_and_imports_cleanly_in_v08`, `src-tauri/tests/pack_contract.rs::forward_compat_pack_v1_with_unknown_future_module_fields_previews_and_imports_cleanly`)

**Side effects:** opens native `.orionpack` save dialog, performs atomic sibling-temp file writes, and executes atomic SQLite transactions in Rust
**Depends on:** db, crypto, platform, commands-search · **Used by:** commands-facade, commands-backup, commands-resources, commands-search
**Not covered by tests:** live native `.orionpack` save dialog interaction on desktop; a pack exported on macOS and imported on Windows (and the reverse) end to end; very large packs near the size limit through the UI
**If it breaks:** stub path leaks or unlinked detection → `path_portability.rs`; false/missed secret warnings → `secret_scanner.rs`; pack JSON schema, classification, or encryption → `pack_codec.rs`; additive preview/validation/apply → `import_planner.rs`; save dialog or IPC wiring → `commands/packs.rs`

### db: SQLite database setup, versioned migrations, and vector extension

**Files:** `src-tauri/src/db.rs`, `src-tauri/src/modules.rs`

**Contract**
- registers the static `sqlite-vec` auto-extension before `Connection::open`, enables WAL mode, foreign keys ON, and 5s busy timeout, and exposes working 384-dim `vec_items` KNN (`src-tauri/tests/db_contract.rs::fresh_database_reaches_schema_version_3_with_sqlite_vec_active`, `src-tauri/tests/db_contract.rs::on_disk_database_sets_wal_fk_busy_timeout_and_survives_reopen`)
- migrates v0, v1, and v2 databases cleanly to `SCHEMA_VERSION` 3 without losing data across all seven tables, preserving `timer_reset_at`, pre-existing vectors, and `ON DELETE CASCADE`, while reopening v3 is a no-op (`src-tauri/tests/db_contract.rs::migrates_schema_v0_database_to_v3_without_losing_any_table_data`, `src-tauri/tests/db_contract.rs::migrates_schema_v1_database_to_v3_preserving_timer_reset_and_all_tables`, `src-tauri/tests/db_contract.rs::migrates_schema_v2_database_to_v3_preserving_vectors_data_and_cascade_fk`, `src-tauri/tests/db_contract.rs::reopening_schema_v3_database_is_noop_and_keeps_all_data`)
- initializes optional module defaults (`module.tasks.enabled` ON, `module.automation.enabled` OFF) on DB startup via `modules.rs`, auto-enabling Automation on v0–v3 upgrades when legacy scripts, env vars, or custom IDE/interpreter settings exist, never overwriting explicit user toggles, and falling back safely on unset/malformed values (`src-tauri/tests/modules_contract.rs::fresh_on_disk_database_defaults_tasks_on_and_automation_off`, `src-tauri/tests/modules_contract.rs::v07_database_without_developer_data_sets_automation_off_and_tasks_on`, `src-tauri/tests/modules_contract.rs::v07_upgrade_auto_enables_automation_for_every_developer_data_trigger`, `src-tauri/tests/modules_contract.rs::explicit_module_settings_are_never_overwritten_on_subsequent_startups`, `src-tauri/tests/modules_contract.rs::unset_and_malformed_setting_values_fall_back_safely_to_module_defaults`, `src-tauri/tests/modules_contract.rs::opening_v0_to_v3_on_disk_databases_migrates_and_initializes_module_defaults`)

**Side effects:** creates app data directory and `data.db` / WAL files on disk, registers process-wide SQLite auto-extension
**Depends on:** ai · **Used by:** app-runtime, commands-workspaces, commands-resources, commands-scripts, commands-search, commands-timers, commands-backup
**Not covered by tests:** concurrent multi-process access, corrupted DB recovery, disk-full handling
**If it breaks:** `vec0` missing errors → extension registration order in `db.rs`; migration failure on upgrade → `apply_versioned_migrations`

### platform: OS-specific surface for Windows and macOS

**Files:** `src-tauri/src/platform/mod.rs`, `src-tauri/src/platform/windows.rs`, `src-tauri/src/platform/macos.rs`

**Contract**
- exposes platform capabilities (`RUNNABLE_SCRIPT_TYPES`, `PREFERRED_APPS`, labels, `DEFAULT_SPOTLIGHT_SHORTCUT`), explains why other-platform/unknown scripts cannot run, falls back unavailable browsers to `"default"`, and converts native file paths to `file://` URLs (`src-tauri/tests/platform_contract.rs::runnable_script_types_are_a_subset_of_storable_types_and_match_platform_info`, `src-tauri/tests/platform_contract.rs::cross_platform_and_unknown_script_types_return_human_readable_unrunnable_reasons`, `src-tauri/tests/platform_contract.rs::unavailable_preferred_browsers_remain_storable_and_fall_back_to_system_default`, `src-tauri/tests/platform_contract.rs::native_path_normalization_converts_local_files_preserves_urls_and_rejects_directories_as_links`)
- on Windows, `open_url_default` validates `http://`/`https://`/`file://` URLs (accepting `&`, `|`, `^`, `%`) and launches via `open::that_detached` (`ShellExecuteExW`) without `cmd /C start` (`src-tauri/tests/windows_launcher_security.rs::windows_platform_source_never_uses_cmd_start_or_unescaped_cmd_fallback_for_launchers`, `src-tauri/tests/windows_launcher_security.rs::default_url_validation_accepts_query_and_shell_metacharacters_and_rejects_disallowed_schemes`)
- on Windows, `spawn_ide` resolves executables via `PATH`/`PATHEXT` (skipping directories and resolving extensionless `.cmd` shims), spawns `.exe`/`.com` directly, isolates `.cmd`/`.bat` shims in env vars under `cmd.exe /D /V:OFF /S /C` without command injection, and rejects shell-injected/invalid inputs (`src-tauri/tests/windows_launcher_security.rs::direct_exe_ide_launch_never_invokes_cmd_and_preserves_metacharacters_in_target_path`, `src-tauri/tests/windows_launcher_security.rs::cmd_shim_ide_launch_isolates_shim_and_target_in_env_vars_without_interpolating_into_cmd_line`, `src-tauri/tests/windows_launcher_security.rs::cmd_shim_execution_handles_ampersand_pipe_caret_percent_and_spaces_without_command_injection`, `src-tauri/tests/windows_launcher_security.rs::spawn_ide_rejects_shell_injected_command_without_executing_cmd_fallback`, `src-tauri/tests/windows_launcher_security.rs::ide_launch_rejects_missing_commands_and_invalid_control_or_quote_characters`, `src-tauri/tests/windows_launcher_security.rs::pathext_resolution_respects_path_and_pathext_precedence_and_skips_directories`)
- spawns specific browsers with profiles, file managers, terminals, and script interpreters (including WSL path/`WSLENV` translation) on Windows and macOS: unverified
- accepts `system` as a storable browser and offers it per platform, with every offered set inside the storable set (`src-tauri/tests/platform_contract.rs::system_browser_is_storable_offered_and_offered_sets_stay_within_storable_set`)

**Side effects:** spawns OS processes (`ShellExecuteExW`, `explorer.exe`, `wt`, `/usr/bin/open`, browsers, IDEs, interpreters), reads `LOCALAPPDATA`, `APPDATA`, `HOME`, `PATH`, `PATHEXT`, `WSLENV`
**Depends on:** nothing · **Used by:** app-runtime, commands-facade, commands-resources, commands-scripts, commands-backup
**Not covered by tests:** live browser/profile discovery, real `ShellExecuteExW` desktop opening, macOS `/usr/bin/open` runtime execution
**If it breaks:** link/IDE/folder fails to open → `windows.rs` or `macos.rs`; wrong script types or browser fallback → `platform/mod.rs`

### ai: local CPU sentence embeddings via MiniLM and candle

**Files:** `src-tauri/src/ai.rs`

**Contract**
- downloads `all-MiniLM-L6-v2` weights from Hugging Face into local app data with serialized locking, HTTP Range resume, `.part` atomic rename, and minimum file-size checks: unverified (inline Rust unit tests in `ai.rs`)
- loads the model once into a `OnceLock` and produces 384-dim L2-normalized `f32` vectors truncated to 256 tokens; `remove_model` deletes cached files on disk: unverified (inline Rust unit tests in `ai.rs`)

**Side effects:** HTTPS downloads from `huggingface.co`, reads/writes/deletes ~90 MB cache files on disk, allocates resident CPU model memory
**Depends on:** nothing · **Used by:** commands-search, db
**Not covered by tests:** network timeout/corrupt partial recovery under integration harness; model inference tests are `#[ignore]`d by default
**If it breaks:** `/ai` search or download fails → `ai.rs`; vector dimension error → `EMBEDDING_DIM` vs `db.rs`

### crypto: password-based backup encryption and decryption

**Files:** `src-tauri/src/crypto.rs`

**Contract**
- encrypts JSON backups with AES-256-GCM and Argon2id (64 MiB, 3 iterations, parallelism 1), binds header as AAD, and decrypts the committed cross-platform v1 fixture (`src-tauri/tests/backup_contract.rs::decrypts_committed_v1_encrypted_backup_fixture`, `src-tauri/tests/backup_contract.rs::encrypted_backup_round_trips_full_database_with_aes_256_gcm_and_argon2id`)
- detects encrypted envelopes via `orionBackup == "encrypted"` and rejects missing/wrong passwords, tampered headers or ciphertext, and excessive KDF memory parameters (`src-tauri/tests/backup_contract.rs::wrong_password_and_damaged_backups_fail_before_touching_stored_data`)

**Side effects:** reads OS CSPRNG (`getrandom`)
**Depends on:** nothing · **Used by:** commands-backup
**Not covered by tests:** zeroization verification beyond Rust type guarantees
**If it breaks:** encrypted backup fails to open or fails cross-platform → `crypto.rs`

### frontend-shell: React entry point, window router, and global timer engine

**Files:** `src/main.tsx`, `src/App.tsx`, `src/types.ts`, `src/utils/version.ts`, `src/utils/notify.ts`, `vite.config.ts`

**Contract**
- applies cached theme and loads platform metadata before first render, then routes by webview label to `Spotlight`, `TimerAlert`, or `MainShell`: unverified
- ticks per-workspace stopwatches and Pomodoros independently across workspace switches, skips logging sessions <1s, logs partial Pomodoro stops without completion alerts, and cancels running timers on workspace deletion (`src/components/__tests__/App.timer.characterization.test.tsx::keeps per-workspace stopwatches ticking independently across workspace switches and logs durations on stop`, `src/components/__tests__/App.timer.characterization.test.tsx::does not log a timer session when stopped in under one second`, `src/components/__tests__/App.timer.characterization.test.tsx::logs partial elapsed seconds when stopping a Pomodoro early without triggering completion feedback`, `src/components/__tests__/App.timer.characterization.test.tsx::cancels a workspace's running Pomodoro when that workspace is deleted so it never logs as an orphan`)
- on Pomodoro completion (even in background), logs full duration, plays two-tone Web Audio beep, requests alert window + native toast, shows a 6s in-app toast, surfaces alert-window failures in error banner, and treats native toast failures as non-fatal (`src/components/__tests__/App.timer.characterization.test.tsx::completes a Pomodoro in the background across workspace switches, logs time, plays beep, requests alert window, and shows auto-dismissing toast`, `src/components/__tests__/App.timer.characterization.test.tsx::surfaces alert window failure in the error banner while treating native toast failure as non-fatal`)
- hydrates the global Default Browser setting into `ResourcesPanel`, refreshes it after Settings changes, and displays a caution fallback toast pointing to Settings → General on `orion-browser-fallback` (`src/App.browser-fallback.test.tsx::displays a fallback toast pointing to Settings -> General when orion-browser-fallback arrives`, `src/App.browser-fallback.test.tsx::passes the hydrated global default browser into ResourcesPanel and updates it after changing Settings -> General`)
- opens `ShareExportDialog` pre-selected to the workspace whose share icon was clicked and toasts the saved path; after a pack import it reloads workspaces and selects the first imported one (`src/App.share-workspace.test.tsx::opens ShareExportDialog pre-selected to the active workspace and shows a toast on export`, `src/App.share-workspace.test.tsx::reloads workspaces and selects the first imported workspace after completing a shared pack import`)
- hydrates optional module state (`Tasks` ON, `Automation & Developer Tools` OFF by default), propagates it to Settings, Workspace, and Share Export, updates Workspace immediately on toggle, broadcasts `orion-modules-changed` on toggle and Personal Backup restore, and re-hydrates module state after full backup restore (`src/components/__tests__/App.modules.test.tsx::starts calm (Tasks ON, Automation OFF) and updates Workspace UI immediately after toggling modules in Settings`, `src/components/__tests__/App.modules.test.tsx::re-hydrates module states in Settings and Workspace immediately after a full Personal Backup restore`)

**Side effects:** reads/writes `localStorage`, schedules `setInterval`/`setTimeout`, plays Web Audio beep, listens for `orion-select-workspace` and `orion-browser-fallback` Tauri events, invokes OS notifications
**Depends on:** ipc-api, workspace-ui, settings-and-overlays, frontend-utils · **Used by:** nothing (entry point)
**Not covered by tests:** live Web Audio playback under strict CSP, webview label routing, optimistic workspace rename/reorder rollback, two toasts arriving together (fallback + export share one slot)
**If it breaks:** timers stop ticking or double-log → `App.tsx`; missing Pomodoro sound/alert → `notify.ts`; wrong window rendered → `App.tsx`

### ipc-api: typed TypeScript wrappers for Tauri commands

**Files:** `src/api/`

**Contract**
- `exportBackupToFile` delegates save dialog and file writing to Rust `export_backup_to_file` without `plugin-fs` or frontend save dialog, returning `null` on cancel; `exportAllData` stays bound to `export_all_data` (`src/api/settings.test.ts::delegates save dialog and file writing to Rust export_backup_to_file without plugin-fs`, `src/api/settings.test.ts::returns null when the Rust save dialog is cancelled`, `src/api/settings.test.ts::keeps exportAllData calling export_all_data for E3 compatibility`)
- exposes typed async wrappers matching all remaining Rust `#[tauri::command]` names and payload shapes, including `src/api/packs.ts` and `linkResourceLocalPath`: unverified (exercised only through mocked component tests)

**Side effects:** Tauri IPC calls (`invoke`) only (no direct filesystem writes)
**Depends on:** frontend-shell (types) · **Used by:** frontend-shell, workspace-ui, settings-and-overlays
**Not covered by tests:** remaining wrappers in `src/api/*.ts` beyond `settings.ts`
**If it breaks:** command name or parameter mismatch errors → `src/api/*.ts` vs `commands/mod.rs`

### workspace-ui: sidebar, resources, scripts, tasks, timer widget, and env vars modal

**Files:** `src/components/Sidebar.tsx`, `src/components/ResourcesPanel.tsx`, `src/components/ResourceSuggestions.tsx`, `src/components/ScriptsSection.tsx`, `src/components/TasksSection.tsx`, `src/components/TimerWidget.tsx`, `src/components/PomodoroHairline.tsx`, `src/components/EnvVarsModal.tsx`, `src/components/ConstellationMark.tsx`

**Contract**
- `Sidebar` renames workspaces on Enter or double-click, trims input, cancels on Escape/blank/unchanged, and disables drag while editing (`src/components/Sidebar.test.tsx::commits a new name on Enter`, `src/components/Sidebar.test.tsx::abandons the edit on Escape`, `src/components/Sidebar.test.tsx::stops the row being draggable while it is being edited`)
- `ResourceSuggestions` distinguishes exact duplicates from keyword/semantic resemblances, formats `file://` URLs as native paths, and emits clicked items (`src/components/ResourceSuggestions.test.tsx::states an exact duplicate as a fact, naming where it lives`, `src/components/ResourceSuggestions.test.tsx::hands back the suggestion that was clicked, so the caller can jump to it`)
- `PomodoroHairline` renders only while a pomodoro runs, clamps width to 0–100%, and stays hidden from assistive tech (`src/components/PomodoroHairline.test.tsx::renders nothing when no pomodoro is running`, `src/components/PomodoroHairline.test.tsx::clamps rather than overflowing the window`)
- `EnvVarsModal` masks stored non-empty values by default (`••••••••`), badges empty values as `Empty`, reveals/hides each row independently via accessible eye toggle, supports one-click row selection (without interfering with eye/delete buttons) that populates `NAME` and focuses a masked-by-default `value` input with its own Show/Hide toggle resetting on save, inserts/updates in alphabetical order while re-masking stored values, rolls back failed deletes, and closes on Escape (`src/components/__tests__/EnvVarsModal.test.tsx::masks stored non-empty values by default while keeping empty values clearly indicated`, `src/components/__tests__/EnvVarsModal.test.tsx::displays an Empty badge on variables with empty values and removes it when a value is saved`, `src/components/__tests__/EnvVarsModal.test.tsx::reveals and hides each stored variable independently with an accessible eye toggle`, `src/components/__tests__/EnvVarsModal.test.tsx::populates NAME and focuses the value input when clicking an existing row, allowing immediate update on Enter`, `src/components/__tests__/EnvVarsModal.test.tsx::does not trigger row-selection edit when clicking a row eye toggle or delete button`, `src/components/__tests__/EnvVarsModal.test.tsx::masks the value input by default, toggles visibility via its accessible eye button, and resets to masked after saving`, `src/components/__tests__/EnvVarsModal.test.tsx::adds a new variable in alphabetical order and masks its stored value`, `src/components/__tests__/EnvVarsModal.test.tsx::updates an existing variable on Enter and re-masks its updated value`, `src/components/__tests__/EnvVarsModal.test.tsx::deletes a variable and rolls back optimistically if backend deletion fails`, `src/components/__tests__/EnvVarsModal.test.tsx::closes on Escape and shows empty state when no variables exist`)
- `ResourcesPanel` offers a single `default` browser option labelled `Default (<current global browser>)` followed by platform-specific browsers (omitting a second `System default` option, normalizing legacy `system` values on edit, preserving unavailable cross-platform browsers, and hiding the profile input on `default` without wiping stored profiles) (`src/components/ResourcesPanel.test.tsx::offers a single Default option labelled with the current global browser followed by platform browsers without System default`, `src/components/ResourcesPanel.test.tsx::includes Safari on macOS while keeping a single Default option`, `src/components/ResourcesPanel.test.tsx::hides the profile field when on default without deleting the entered profile value`, `src/components/ResourcesPanel.test.tsx::preserves stored profileName when editing an existing link from Chrome to Default`, `src/components/ResourcesPanel.test.tsx::normalizes a legacy system preferredApp cleanly in the inline editor without offering System default`, `src/components/ResourcesPanel.test.tsx::preserves an unavailable cross-platform browser in the inline editor without offering System default`)
- `ResourcesPanel` renders unlinked portable stubs and foreign-OS local paths dimmed with an `Unlinked` badge, tooltip, disabled launch buttons, and one-step `Link local path…` relinking via `linkResourceLocalPath` (`src/components/ResourcesPanel.test.tsx::renders portable stubs and foreign-OS local paths dimmed with an Unlinked badge, tooltip, disabled launch, and Link local path action`, `src/components/ResourcesPanel.test.tsx::relinks an unlinked item via linkResourceLocalPath and immediately makes it launchable (and handles cancel)`)
- `ResourcesPanel` dynamically hides/shows `TasksSection`, `ScriptsSection`, and folder IDE/Terminal quick-launch buttons (leaving folders with a clean `Open` button when Automation is OFF) while keeping Focus Timer always-on Core (`src/components/ResourcesPanel.test.tsx::hides ScriptsSection and folder IDE/Terminal buttons by default when Automation is OFF while keeping Tasks, Resources, and Focus Timer`, `src/components/ResourcesPanel.test.tsx::reveals ScriptsSection and folder IDE/Terminal buttons when Automation is ON`, `src/components/ResourcesPanel.test.tsx::hides TasksSection when Tasks module is OFF and restores it when turned back ON`)
- `ResourcesPanel`, `ScriptsSection`, `TasksSection`, and `TimerWidget` manage CRUD, drag-reorder, script output display, and clipboard copy: unverified

**Side effects:** invokes `ipc-api`, writes to OS clipboard, shows native confirm dialogs
**Depends on:** ipc-api, frontend-utils · **Used by:** frontend-shell
**Not covered by tests:** `ScriptsSection`, `TasksSection`, `TimerWidget`, resource create/delete/reorder in `ResourcesPanel`, workspace creation/deletion/reordering in `Sidebar`, the header share icon in isolation
**If it breaks:** resource/script/task UI broken or stale → corresponding component in `src/components/`; env secrets visible on screen → `EnvVarsModal.tsx`; unlinked row launchable or a valid path shown Unlinked → `isUnlinkedResource` in `frontend-utils`

### settings-and-overlays: modular Settings tabs, backup dialogs, Spotlight, and TimerAlert

**Files:** `src/components/SettingsView.tsx`, `src/components/settings/SettingsControls.tsx`, `src/components/settings/GeneralSettingsTab.tsx`, `src/components/settings/ModulesSettingsTab.tsx`, `src/components/settings/AiSearchSettingsTab.tsx`, `src/components/settings/DataSettingsTab.tsx`, `src/components/ExportPasswordDialog.tsx`, `src/components/ShareExportDialog.tsx`, `src/components/ImportPackDialog.tsx`, `src/components/ShortcutInput.tsx`, `src/components/ThemePicker.tsx`, `src/components/Spotlight.tsx`, `src/components/TimerAlert.tsx`

**Contract**
- `SettingsView` shell switches cleanly across four self-contained tabs (`General`, `Modules`, `AI Search`, `Data`), keeping `General` calm without IDE/Interpreter inputs (`src/components/__tests__/SettingsView.characterization.test.tsx::switches cleanly across General, Modules, AI Search, and Data tabs and keeps General calm`, `src/components/settings/ModulesSettingsTab.test.tsx::renders four tabs (General, Modules, AI Search, Data) and displays module toggle cards`)
- `GeneralSettingsTab` hydrates preferences, rolls back failed startup/theme/shortcut writes, clamps Pomodoro duration (1–180), and exposes log-folder/updater actions (`src/components/__tests__/SettingsView.characterization.test.tsx::hydrates settings and persists startup toggle with rollback on error`, `src/components/__tests__/SettingsView.characterization.test.tsx::clamps pomodoro duration on blur and Enter and exposes log/update actions`, `src/components/__tests__/SettingsView.characterization.test.tsx::updates the Spotlight shortcut and rolls back when backend rejects a conflict`, `src/components/__tests__/SettingsView.characterization.test.tsx::switches themes immediately, persists to settings, and rolls back on failure`)
- `ModulesSettingsTab` renders module toggle cards with error rollback and hosts `Default IDE Command` and `Custom Interpreters` inline inside the `Automation & Developer Tools` card when enabled (preserving 500ms debounced saves, Enter/unmount flush, rollback, and stored values across toggle cycles) (`src/components/settings/ModulesSettingsTab.test.tsx::persists module toggles via updateSetting and rolls back with error on failure`, `src/components/settings/ModulesSettingsTab.test.tsx::renders inline Automation settings inside the Automation module card and preserves edited values across toggle cycles`, `src/components/__tests__/SettingsView.characterization.test.tsx::hides IDE and Custom Interpreter settings when Automation is OFF and reveals them inline inside the Automation card when enabled without clearing stored values on disable`, `src/components/__tests__/SettingsView.characterization.test.tsx::debounces path saves by 500ms, trims values, and rolls back on save failure`, `src/components/__tests__/SettingsView.characterization.test.tsx::flushes debounced path edits immediately on Enter without double-saving`, `src/components/__tests__/SettingsView.characterization.test.tsx::flushes pending debounced path edits on unmount`)
- `AiSearchSettingsTab` downloads/rebuilds the semantic index with resumable errors, warns on unindexed items, and confirms before removing the model (`src/components/__tests__/SettingsView.characterization.test.tsx::downloads and builds the semantic index and reports resumable errors`, `src/components/__tests__/SettingsView.characterization.test.tsx::warns on unindexed items and confirms before removing the AI model`)
- `DataSettingsTab` + `ExportPasswordDialog` default to encrypted export via `exportBackupToFile`, handle cancel/errors, detect encrypted imports, allow retrying wrong passwords without re-picking, report cross-platform unrunnable scripts, and dismiss on Cancel/Escape (`src/components/ExportPasswordDialog.test.tsx::offers encryption by default`, `src/components/ExportPasswordDialog.test.tsx::will not export until the two passwords match`, `src/components/ExportPasswordDialog.test.tsx::warns plainly when encryption is turned off, and sends no password`, `src/components/__tests__/SettingsView.characterization.test.tsx::exports encrypted and plaintext backups via exportBackupToFile and handles cancel/errors`, `src/components/__tests__/SettingsView.characterization.test.tsx::imports a plaintext backup after confirmation and reports cross-platform unrunnable scripts`, `src/components/__tests__/SettingsView.characterization.test.tsx::imports an encrypted backup and lets the user retry a wrong password without re-picking the file`, `src/components/__tests__/SettingsView.characterization.test.tsx::dismisses the import confirmation dialog on Cancel or Escape without importing`)
- `GeneralSettingsTab` Default Browser starts at System default, offers System default + Chrome/Edge/Firefox (+ Safari on macOS), persists `default_browser`, and rolls back on failure (`src/components/settings/GeneralSettingsTab.test.tsx::defaults to System default when unset and offers only Windows browsers on Windows`, `src/components/settings/GeneralSettingsTab.test.tsx::offers Safari in addition to the other browsers on macOS`, `src/components/settings/GeneralSettingsTab.test.tsx::hydrates stored default_browser, persists changes, and rolls back on failure`)
- `DataSettingsTab` shows separate Personal Backup (`Export data backup`, `Restore backup…`) and Share Workspaces (`Export selected…`, `Import shared pack…`) sections, opening `ImportPackDialog` and `ShareExportDialog` with active module states (`src/components/settings/DataSettingsTab.test.tsx::renders distinct Personal Backup and Share Workspaces sections with separate actions`, `src/components/settings/DataSettingsTab.test.tsx::restores a personal backup from Restore backup… after confirmation and surfaces pack-refusal errors`, `src/components/settings/DataSettingsTab.test.tsx::opens ImportPackDialog from Import shared pack… and notifies onPackImported with firstWorkspaceId`, `src/components/settings/DataSettingsTab.test.tsx::opens ShareExportDialog from Export selected… and reports saved pack path`, `src/components/settings/DataSettingsTab.test.tsx::propagates enabled modules into ShareExportDialog and ImportPackDialog`)
- `ShareExportDialog` renders a wider two-column split modal (`max-w-2xl`) with Workspaces on the left, Export options on the right, custom dark-token checkboxes, live footer selection summary, and module-aware `Include` visibility (hiding disabled-module checkboxes and omitting the `Include` block when all optional modules are OFF, forcing disabled flags `false`, and skipping secret scanning when Automation is OFF) (`src/components/ShareExportDialog.test.tsx::initializes with Scripts and Env var keys checked, Tasks unchecked, and Portable stubs selected`, `src/components/ShareExportDialog.test.tsx::disables export until at least one workspace is selected and submits single-select with suggested name`, `src/components/ShareExportDialog.test.tsx::displays non-blocking secret-scan warnings and refreshes them when selection or scripts toggle changes`, `src/components/ShareExportDialog.test.tsx::renders the script secret warning directly beneath Scripts and before Env var keys and Tasks`, `src/components/ShareExportDialog.test.tsx::switches Local folders & files via a 3-way segmented control showing only the active caption`, `src/components/ShareExportDialog.test.tsx::closes quietly on save-dialog cancel and surfaces backend errors`, `src/components/ShareExportDialog.test.tsx::supports optional password encryption toggle with matching validation and submits password`, `src/components/ShareExportDialog.test.tsx::renders a wider two-column split layout with Workspaces on the left, Export options on the right, and custom-styled checkboxes`, `src/components/ShareExportDialog.test.tsx::updates the live footer selection summary with workspace count and suggested pack filename`, `src/components/ShareExportDialog.test.tsx::hides Scripts and Environment variable keys, forces them false, and skips secret scanning when Automation is OFF`, `src/components/ShareExportDialog.test.tsx::hides Tasks and forces includeTasks false when Tasks module is OFF`, `src/components/ShareExportDialog.test.tsx::omits the Include section entirely and forces all optional flags false when both modules are OFF`)
- `ImportPackDialog` prompts up front for passwords on encrypted packs/backups, labels matching workspaces as *Duplicate* (default *Merge missing items*), expands the scripts review list, shows a calm skipped-module notice (no inline enable toggle) when selected pack items belong to an OFF module, and renders the post-import summary (`src/components/ImportPackDialog.test.tsx::lists all workspaces checked by default, flags duplicates, and expands the scripts review list`, `src/components/ImportPackDialog.test.tsx::submits per-workspace duplicate choices (defaulting to merge) and supports Apply to all duplicates`, `src/components/ImportPackDialog.test.tsx::prompts for password up front on encrypted files, reports wrong password inline, and unlocks for import`, `src/components/ImportPackDialog.test.tsx::cancels on Cancel or Escape without importing`, `src/components/ImportPackDialog.test.tsx::shows a calm skipped-module notice without an inline toggle when Automation is OFF`, `src/components/ImportPackDialog.test.tsx::updates disabled-module notices when Tasks is OFF and when workspaces are deselected`, `src/components/ImportPackDialog.test.tsx::renders accurate zero-added skipped summary after importing with Automation OFF`)
- `Spotlight` opens the main window on empty/whitespace Enter, ignores bare scope prefixes, routes unlinked hits to `open_workspace`, omits `scripts` and `/script` hints when Automation is OFF, opens main on clicking the `/script` disabled notice, and stays live-synced via `orion-modules-changed` and window focus (`src/components/Spotlight.test.tsx::opens the main window and hides Spotlight when pressing Enter on an empty search`, `src/components/Spotlight.test.tsx::preserves search results, arrow navigation, Enter execution, and Escape dismissal`, `src/components/Spotlight.test.tsx::opens the owning workspace without launching when selecting an unlinked resource alongside its workspace`, `src/components/Spotlight.test.tsx::omits scripts from placeholder and /script from filter tip when Automation is OFF, and shows both when ON`, `src/components/Spotlight.test.tsx::opens the main window without executing a script when clicking the /script disabled notice`, `src/components/Spotlight.test.tsx::updates placeholder, filter tip, and active search live when orion-modules-changed arrives`, `src/components/Spotlight.test.tsx::refreshes module state on window focus as a fallback when summoned after a toggle`)
- `TimerAlert` loads pending/emitted alerts and auto-dismisses after 8s: unverified

**Side effects:** triggers debounced settings writes, native confirm/file pickers, auto-updater checks, Tauri window events (`emitTo`/`listen`), document body transparency override
**Depends on:** ipc-api, frontend-utils · **Used by:** frontend-shell
**Not covered by tests:** `TimerAlert.tsx`, live updater download/install flow, Spotlight focus/hide on a real desktop, the real file picker feeding `ImportPackDialog`
**If it breaks:** General/AI/Data settings broken → `src/components/settings/*.tsx`; quick search stuck → `Spotlight.tsx`; alert stuck open → `TimerAlert.tsx`

### frontend-utils: pure helpers for platform info, paths, reorder, themes, and constellations

**Files:** `src/utils/platform.ts`, `src/utils/paths.ts`, `src/utils/reorder.ts`, `src/utils/theme.ts`, `src/utils/constellation.ts`, `src/utils/modules.ts`, `design/mark.js`

**Contract**
- `platform` adopts backend `PlatformInfo`, keeps fallback on error/malformed payloads, computes script runnability/labels, and formats shortcuts per OS (`src/utils/platform.test.ts::adopts what the backend reports`, `src/utils/platform.test.ts::follows the platform, not the stored type list`, `src/utils/platform.test.ts::uses glyphs with no separator on a Mac`)
- `displayTarget`, `isUnlinkedResource`, and `unlinkedReason` convert `file://` URLs back to readable paths and classify portable stubs and foreign-OS local paths per host OS (`src/utils/paths.test.ts::turns a drive-letter file URL back into a native path`, `src/utils/paths.test.ts::shows a POSIX path with forward slashes, on either platform`, `src/utils/paths.test.ts::treats portable stubs as unlinked on both Windows and macOS and web links as always linked`, `src/utils/paths.test.ts::distinguishes native absolute paths from foreign-OS paths on Windows and macOS`)
- `moveItem` reorders arrays immutably without dropping items (`src/utils/reorder.test.ts::moves an item downwards to the target's position`, `src/utils/reorder.test.ts::preserves every item, so a reorder can never drop one`)
- `theme` validates and persists the 4 shipped themes (`graphite` default) and `constellation` stays bit-for-bit aligned with `design/mark.js` (`src/utils/theme.test.ts::puts the theme on the document element`, `src/utils/constellation.parity.test.ts::produces the same geometry for the same seed`)
- `modules` declares the static workspace module registry (`Tasks` ON, `Automation & Developer Tools` OFF), resolves/hydrates/persists module toggles with error rollback, broadcasts `orion-modules-changed` across windows, and derives Spotlight placeholder and filter hints dynamically (`src/utils/modules.test.ts::declares Tasks (default ON) and Automation & Developer Tools (default OFF) with surface descriptors`, `src/utils/modules.test.ts::resolves defaults from empty settings, parses explicit booleans, and falls back safely on malformed values`, `src/utils/modules.test.ts::hydrates module state from getSettings and persists toggles via updateSetting`, `src/utils/modules.test.ts::rolls back optimistic toggle state and reports error when persistence fails`, `src/utils/modules.test.ts::supports external hydration without issuing a duplicate getSettings call and optional cross-window broadcast`, `src/utils/modules.test.ts::derives Spotlight placeholder and filter tip dynamically from enabled modules`)

**Side effects:** reads/writes `localStorage` (`orion.theme`), sets `data-theme` on `document.documentElement`, calls `get_platform_info` IPC once
**Depends on:** nothing · **Used by:** frontend-shell, workspace-ui, settings-and-overlays
**Not covered by tests:** `useDragReorder` DOM drag-and-drop hook events
**If it breaks:** garbled file paths → `paths.ts`; wrong OS labels/shortcuts → `platform.ts`; theme flashes on startup → `theme.ts`


### release-tooling: version bumping, release preflight, bundle verification, checksums, and release assets (CI only)

**Files:** `scripts/release_version.py`, `scripts/release_verify.py`

**Contract**
- `release_version.py bump <X.Y.Z[-pre]>` updates all five version-bearing manifests preserving formatting and line endings, and rejects a leading `v` or malformed semver without touching files (`tests/test_release_version.py::test_bump_accepts_stable_and_prerelease_semver_and_preserves_formatting_and_line_endings`, `tests/test_release_version.py::test_bump_rejects_leading_v_and_malformed_semver_without_touching_files`)
- `preflight <vX.Y.Z>` rejects malformed tags, names the single drifting manifest, and checks `RELEASE_NOTES.md` line 1 matches the tag; the live repo passes it (`tests/test_release_version.py::test_preflight_rejects_malformed_tags`, `tests/test_release_version.py::test_preflight_fails_with_clear_diagnostics_when_any_single_manifest_drifts`, `tests/test_release_version.py::test_preflight_validates_release_notes_missing_empty_stale_and_prefix_collision`, `tests/test_release_version.py::test_live_repo_is_synced_and_passes_preflight`)
- `release_verify.py verify-macos` / `verify-windows` fail on missing or empty installers, failed signature check, stray macOS updater artifacts, or an updater JSON with the wrong version, missing Windows target or any darwin entry (`tests/test_release_verify.py::test_verify_macos_fails_when_signature_verifier_exits_non_zero`, `tests/test_release_verify.py::test_verify_macos_fails_when_unexpected_updater_tarball_or_sig_exists`, `tests/test_release_verify.py::test_verify_windows_fails_on_updater_json_missing_invalid_or_version_mismatch`, `tests/test_release_verify.py::test_verify_windows_fails_when_any_macos_darwin_platform_entry_exists`)
- `checksums` writes deterministic sorted lowercase SHA-256 lines; asset download strips auth on cross-host redirects and upload clobbers an existing asset (`tests/test_release_verify.py::test_checksums_writes_deterministic_lowercase_two_space_sorted_lf_output`, `tests/test_release_verify.py::test_download_release_asset_paginates_strips_auth_on_cross_host_redirect_and_writes_file`, `tests/test_release_verify.py::test_upload_release_asset_clobbers_existing_asset_and_uploads_file_bytes`)

**Side effects:** rewrites manifest files (bump), writes `GITHUB_OUTPUT` and checksum files, runs `codesign`, makes HTTPS calls to the GitHub Releases API using `GITHUB_TOKEN`
**Depends on:** nothing (stdlib Python) · **Used by:** `.github/workflows/` release and test-build pipelines (outside the app)
**Not covered by tests:** a real signed release end to end (verified once live in issue 023, not repeatable in CI); GitHub API rate limiting
**If it breaks:** release stops at Stage 1 → `release_version.py preflight` (usually version drift or RELEASE_NOTES line 1); Stage 4 fails after build → `release_verify.py`
