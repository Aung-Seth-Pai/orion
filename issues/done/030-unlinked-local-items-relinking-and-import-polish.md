# 030: Unlinked local items, native relinking, Spotlight routing, and post-import polish

- **Parent PRD:** `issues/prd.md`
- **Type:** AFK
- **Blocked by:** `issues/026-share-workspaces-ux-and-plaintext-pack-export.md`
  `issues/028-additive-pack-import-and-restore-guard.md`

## What to build

Make portable stubs and cross-OS local paths first-class **Unlinked** items across the resources panel, native relinking, and Spotlight search, and finish post-import polish (background semantic indexing and empty env-var badges).

- **Unlinked detection & UI (`ResourcesPanel`):** Using Path Portability's unlinked rule (portable stubs and foreign-OS paths that aren't valid native absolute paths on the current OS), render unlinked folders and `file:` links as dimmed rows with an **"Unlinked"** badge and explanatory tooltip, disable launching, and provide a **"Link local path…"** action mirroring the inert-script visual pattern.
- **Native relinking (`link_resource_local_path`):** New IPC command taking a resource ID, opening the native folder or file picker (chosen by resource type) parented to the main window, normalizing the chosen path through the existing resource update path, and returning the updated resource (or `null`/none if cancelled). Once linked, the item immediately becomes a normal launchable resource. Update `commands_contract.rs` (bringing the pinned command count to 49).
- **Spotlight search routing:** Update keyword and semantic search (`commands/search.rs`) so unlinked resources return the existing `open_workspace` action targeting the resource's workspace rather than `launch_resource`, allowing recipients to locate and relink them from Spotlight.
- **Post-import polish:**
  - Queue imported workspaces, resources, and scripts for background semantic embedding after a successful pack import when semantic search is enabled, without blocking the import response.
  - Display an **"Empty"** badge on env vars with empty values in the Env Vars editor (`EnvVarsModal`).

See `issues/prd.md` sections **User Stories (74–81)**, **Implementation Decisions (Path Portability, Search, Background indexing, New IPC commands, Frontend)**, and **Testing Decisions**.

## Acceptance criteria

- [x] Unlinked resources (portable stubs and foreign-OS local paths from cross-OS restores) render dimmed in `ResourcesPanel` with an "Unlinked" badge, explanatory tooltip, launch disabled, and a "Link local path…" action
- [x] `link_resource_local_path` IPC command is registered with camelCase JSON, pinned in `commands_contract.rs` (all 44 existing contracts unchanged), chooses folder vs. file picker by resource type, normalizes via the existing update path, and returns the updated resource or none on cancel
- [x] Keyword and semantic search return the `open_workspace` action (targeting the resource's workspace) for unlinked resources instead of `launch_resource`, verified in contract tests
- [x] Successful pack import with semantic search enabled queues imported workspaces, resources, and scripts for background embedding without blocking the import response
- [x] `EnvVarsModal` displays an "Empty" badge on env var keys whose value is empty
- [x] Rust contract/unit tests and Vitest/RTL frontend tests cover unlinked rendering, relink action, search routing, background indexing trigger, and the Empty badge
- [x] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(030)` in the code wherever it lives in code

## Compromises allowed

- [skipped] Real-desktop verification of native folder/file picker for relinking unlinked items instead of automated desktop UI testing → resolved in `issues/031-real-desktop-qa-walkthrough-v070.md`

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(030)` comment, where 030 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## Compromises to resolve

- [x] [skipped] Background semantic search indexing for imported items and "Empty" badge in Env Vars editor → background indexing queued after pack import and Empty badge shown in EnvVarsModal (from `issues/028-additive-pack-import-and-restore-guard.md`)

Before starting, check `issues/compromises.md` for open entries owned by this issue, including any added while earlier issues were implemented, and search the code for their `COMPROMISE(` markers. This issue isn't done until each one is resolved: replaced with the intended design, or kept by an explicit user decision. Then its markers are removed and its register entry is updated.

## User stories addressed

- User story 74: As a recipient with semantic search enabled, I want imported items indexed in the background, so that they show up in AI search without a manual re-index.
- User story 75: As a recipient, I want env vars with empty values marked "Empty" in the variables editor, so that I know which ones to fill in.
- User story 76: As a recipient, I want portable stubs shown as dimmed rows with an "Unlinked" badge and an explanatory tooltip, so that I understand they came without a local path.
- User story 77: As a recipient, I want launching an unlinked item to be disabled, so that I never get a confusing "does not exist" error.
- User story 78: As a recipient, I want a "Link local path…" action that opens a native folder or file picker, so that I can attach the item to my own copy in one step.
- User story 79: As a recipient who links a path, I want the item to become a normal launchable resource immediately, so that relinking feels finished.
- User story 80: As a recipient, I want unlinked items to appear in Spotlight and open their workspace when chosen, so that I can find and fix them from search.
- User story 81: As an Orion user who restored a Windows backup on macOS (or the reverse), I want items whose paths aren't valid on this OS to show as Unlinked too, so that cross-platform restores get the same clear treatment.

## Decisions

- **2026-12-10 (E3 search contract test fixture):** Approved updating `scoped_keyword_search_ai_status_and_camel_case_contract` in `src-tauri/tests/commands_contract.rs` to use a host-native `SAMPLE_FOLDER_PATH` (`r"C:\work\orion"` on Windows, `"/work/orion"` on macOS). Spotlight search (`search_keyword_in_conn` and `hydrate_semantic_hit`) must route **both** portable stubs and cross-OS foreign paths to `action = "open_workspace"` with `id = workspace_id` per User Stories 80–81.

## Progress notes

**Completed in this iteration:**
- Added `isUnlinkedResource` and `unlinkedReason` in `src/utils/paths.ts` (matching Rust `path_portability::is_unlinked_resource` for Windows and macOS), with unit tests in `src/utils/paths.test.ts`.
- Updated `src/components/ResourcesPanel.tsx` to render unlinked portable stubs and foreign-OS local paths dimmed with an `"Unlinked"` badge, explanatory tooltip, disabled launch buttons (IDE, Terminal, Open, Launch), and a `"Link local path…"` action button calling `linkResourceLocalPath`, with Vitest/RTL tests in `src/components/ResourcesPanel.test.tsx`.
- Implemented `link_resource_local_path` (plus `link_resource_local_path_in_conn` and `picker_kind_for_resource_type`) in `src-tauri/src/commands/resources.rs`, registered it in `src-tauri/src/lib.rs`, added an unlinked guard to `launch_resource`, wrapped it in `src/api/resources.ts`, added `COMPROMISE(030)` markers for real-desktop picker verification, and appended the camelCase contract test to `src-tauri/tests/commands_contract.rs`.
- Implemented post-import background semantic indexing (`IndexableItem`, `index_items_in_conn_with_embedder`, `spawn_index_items` in `src-tauri/src/commands/search.rs`; `collect_import_plan_index_items`, `import_workspace_pack_with_index_items_into_conn`, and non-blocking `spawn_index_items` call in `src-tauri/src/commands/packs.rs`), with contract test in `src-tauri/tests/pack_contract.rs`.
- Added the `"Empty"` badge for empty-valued variables in `src/components/EnvVarsModal.tsx`, appended a test to `src/components/__tests__/EnvVarsModal.test.tsx`, removed the resolved `COMPROMISE(028)` marker from `commands/packs.rs`, and marked the `028 -> 030` row resolved in `issues/compromises.md`.

**Completed in final iteration:**
- Wired Spotlight search routing in `src-tauri/src/commands/search.rs` (`resource_search_result`, `search_keyword_in_conn`, `hydrate_semantic_hit`, and extracted `search_semantic_in_conn`) so both portable stubs and cross-OS foreign paths return `action = "open_workspace"` with `id = workspace_id` in keyword and semantic search, and updated `test_db_with_vectors` to use a host-native sample folder path for Windows/macOS CI parity.
- Updated `src/components/Spotlight.tsx` result list keys to avoid duplicate React keys when multiple `open_workspace` results target the same workspace.
- Added contract test `unlinked_resources_route_to_open_workspace_in_keyword_and_semantic_search` in `src-tauri/tests/commands_contract.rs` (additive only) and Vitest/RTL test in `src/components/Spotlight.test.tsx`.
