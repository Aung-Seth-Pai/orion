# 042: Module-aware Spotlight search, /script inert notice, and cross-window sync

- **Parent PRD:** `issues/prd-v0.8-modular-workspace.md`
- **Type:** AFK
- **Blocked by:** `issues/038-modular-workspace-foundation-and-modules-tab.md`

## What to build

Enforce `Automation & Developer Tools` module visibility in Spotlight search (both Rust backend and Spotlight webview) and keep the separate Spotlight window synchronized live with module toggle changes in the main window:

1. **Rust `search_all` enforcement:**
   - Check `Automation` module state on the SQLite connection during `search_all` (keeping the IPC signature unchanged per E3).
   - When Automation is OFF: unscoped keyword search and `/ai` semantic KNN search exclude `script` results without deleting or modifying `vec_items` (so re-enabling Automation restores semantic script hits immediately without reindexing).
   - When Automation is OFF and the user explicitly types `/script` (with or without a query), return a single inert `notice` result directing the user to `Settings → Modules` (matching the existing `/ai` missing-model notice pattern).
2. **Dynamic Spotlight UI & Cross-Window Sync:**
   - Update `Spotlight` to derive its placeholder (`"Search workspaces, links, folders…"` vs `"Search workspaces, links, folders, scripts…"`) and filter tip (omitting `/script` when Automation is OFF) from the frontend module registry.
   - Emit a cross-window Tauri event (e.g., `orion-modules-changed`) from the main window whenever a module toggle persists (and refresh module settings in Spotlight on window focus as a fallback), so Spotlight updates immediately without restarting Orion.

See the PRD's **Implementation Decisions (Search & Spotlight Enforcement)** and **Testing Decisions** sections.

## Acceptance criteria

- [x] When Automation is OFF, Rust `search_all` omits scripts from unscoped keyword search and `/ai` semantic search while leaving `vec_items` rows intact; re-enabling Automation immediately returns script results again without reindexing.
- [x] When Automation is OFF, typing `/script ...` returns a single inert `notice` item explaining that Automation & Developer Tools is off and can be enabled in `Settings → Modules` (and clicking it opens the main window).
- [x] When Automation is OFF, Spotlight's placeholder omits `"scripts"` and its filter tip omits `"/script"`; when ON, both appear as before.
- [x] Toggling Automation in the main window updates Spotlight live (via cross-window sync event and/or focus refresh) without restarting Orion.
- [x] Rust contract tests cover `search_all` keyword, `/ai`, and `/script` behavior with Automation OFF vs ON; Vitest tests cover Spotlight dynamic placeholder, filter tip, and live sync.
- [x] `tsc`, `vitest`, `cargo test --lib`, and `cargo clippy -- -D warnings` all pass.
- [x] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(042)` in the code wherever it lives in code.

## Compromises allowed

None planned.

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(042)` comment, where 042 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## Compromises to resolve

- [x] [skipped] Spotlight UI, Rust `search_all`, and cross-window sync do not yet enforce `Automation` module visibility → backend enforcement, dynamic Spotlight hints, and live cross-window sync implemented and tested (from `issues/038-modular-workspace-foundation-and-modules-tab.md`)

Before starting, check `issues/compromises.md` for open entries owned by this issue, including any added while earlier issues were implemented, and search the code for their `COMPROMISE(` markers. This issue isn't done until each one is resolved: replaced with the intended design, or kept by an explicit user decision. Then its markers are removed and its register entry is updated.

## User stories addressed

- User story 14: As a user who toggles Automation & Developer Tools OFF and back ON, I want my previously indexed scripts to be searchable in `/ai` semantic search immediately without needing to re-download the model or reindex, so that toggling feels instant and lossless.
- User story 32: As a user with Automation & Developer Tools OFF opening Spotlight, I want the search placeholder to say "Search workspaces, links, folders…" (omitting "scripts") and the filter tip to omit `/script`, so that Spotlight reflects my active modules.
- User story 33: As a user with Automation & Developer Tools OFF running an unscoped keyword search or `/ai` semantic search in Spotlight, I want stored scripts to be excluded from the results, so that hidden scripts never leak into search results.
- User story 34: As a user with Automation & Developer Tools OFF who explicitly types `/script` followed by a query in Spotlight, I want to see a single inert notice explaining that Automation & Developer Tools is off and can be enabled in Settings → Modules, so that the command fails helpfully rather than silently.
- User story 35: As a user who toggles Automation & Developer Tools ON or OFF in the main window and then immediately summons Spotlight, I want Spotlight's placeholder, filter hints, and search behavior to reflect the new toggle state without restarting Orion, so that both windows stay in sync.
