# 010: Extract Search and AI backend domain

- **Parent PRD:** `issues/prd.md`
- **Type:** AFK
- **Blocked by:** `issues/007-extract-commands-facade-and-workspaces-domain.md`

## What to build

Extract the **Search & AI** domain from the commands facade into a cohesive deep module (`src-tauri/src/commands/search.rs`) with zero behavior change. Keep scoped keyword search (`/ws`, `/link`, `/folder`, `/script`), semantic `/ai` KNN search and hit hydration, background vector indexing helpers, vector deletion/clearing, full reindexing, and AI model status/removal together in one self-contained module along with their inline unit tests, re-exported transparently through `commands/mod.rs`.

See `issues/prd.md` (Phase 3 — Backend Deep-Module Extraction) and `docs/expectations.md` (`E3`, `N3`).

## Acceptance criteria

- [ ] `src-tauri/src/commands/search.rs` owns `search_all`, `reindex_all`, `remove_ai_model`, `get_ai_status`, scoped query parsing, KNN vector search/hydration, background indexing helpers (`spawn_index_item`, `delete_vectors`, `clear_vector_index`), and their inline unit tests
- [ ] `commands/mod.rs` re-exports all extracted commands and exposes internal indexing helpers cleanly to sibling command modules (`workspaces`, `resources`, `scripts`, `backup`)
- [ ] All characterization tests (`001`, `002`) pass unmodified, and `cargo test --lib` + `cargo clippy --lib --all-targets -- -D warnings` pass cleanly on Windows and macOS
- [ ] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(010)` in the code wherever it lives in code

## Compromises allowed

None planned.

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(010)` comment, where 010 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## User stories addressed

- User story 3: As the React frontend, I want all 44 Tauri IPC command names, request shapes, and `camelCase` JSON response structures to remain unchanged while the Rust backend is reorganized, so that no UI action breaks (`E3`).
- User story 11: As a maintainer new to Rust and Tauri, I want the monolithic backend command file split into a small set of deep, domain-aligned modules behind a single re-exporting facade, so that each area is easy to read, reason about, and test without chasing logic across dozens of shallow files (`N3`).
