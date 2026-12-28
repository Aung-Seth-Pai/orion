# 043: Real-desktop QA walkthrough, bundle budget check, and system-map refresh (v0.8.0)

- **Parent PRD:** `issues/prd-v0.8-modular-workspace.md`
- **Type:** HITL
- **Blocked by:**
  - `issues/039-relocate-automation-settings-and-update-e5.md`
  - `issues/040-v07-upgrade-and-backup-restore-module-detection.md`
  - `issues/041-module-aware-share-export-safe-pack-import-and-fixtures.md`
  - `issues/042-module-aware-spotlight-search-and-cross-window-sync.md`

## What to build

Run a real-desktop QA walkthrough of Orion v0.8.0 alongside automated non-functional budget verification and documentation updates:

- Measure production frontend bundle size and build time (`npm run build`) against **N1** (≤ 300 KB raw / ≤ 90 KB gzip) and **N2** (≤ 15 s).
- Walk through the real desktop app on the host OS across `main` and `spotlight` windows:
  - Fresh install calm UX (Tasks ON, Automation OFF, folder card shows clean Open button, no banners, General tab calm).
  - Live toggling in `Settings → Modules` (Tasks & Automation ON/OFF, inline IDE/Interpreter settings with debounced save, non-destructive data preservation).
  - Live `main` ↔ `spotlight` sync (placeholder, `/script` hint, and `/script` inert notice updating without restart).
  - Share Export hiding disabled modules and Import Pack hard-skipping disabled-module items with calm notice.
  - v0.7 database upgrade / v0.7 Personal Backup restore auto-enabling Automation when scripts or env vars exist.
- Refresh `docs/system-map.md` to document the new backend module engine, frontend module registry, and `Modules` Settings tab.

## Human input needed

The user needs to run and inspect the live desktop Tauri app (`npm run tauri dev` or built binary) to verify visual polish, cross-window Spotlight sync, and calm fresh-install UX across themes, and sign off on any real-desktop QA findings.

## Acceptance criteria

- [x] `npm run build` stays within **N1** (306.12 KB raw / 87.34 KB gzip — accepted by user, N1 raw budget updated to ≤ 320 KB raw / ≤ 90 KB gzip) and **N2** (`vite build` 5.05 s), with exact numbers recorded.
- [x] QA review completed: full design & security audit + all automated suites (265 Vitest, 128 Rust lib + 8 contract suites, 59 Python) green; live desktop walkthrough accepted by user and recorded in `qa/plan-2026-12-28.md` and `issues/compromises.md`.
- [x] `docs/system-map.md` is refreshed to accurately reflect all new and modified v0.8.0 modules and tests (`check_map.py` clean).
- [x] All checks (`tsc`, `vitest`, `cargo test --lib --tests`, Python suite, `check_map.py`, `expectations.py`) are green and zero open compromises remain in `issues/compromises.md`.

## Compromises allowed

None planned.

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(043)` comment, where 043 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## Compromises to resolve

- [ ] [skipped] Real-desktop verification across `main` and `spotlight` windows, bundle budget (N1/N2) verification, and `docs/system-map.md` refresh are deferred to QA → verified on real desktop, N1/N2 measured, and system map refreshed (from `issues/038-modular-workspace-foundation-and-modules-tab.md`)

Before starting, check `issues/compromises.md` for open entries owned by this issue, including any added while earlier issues were implemented, and search the code for their `COMPROMISE(` markers. This issue isn't done until each one is resolved: replaced with the intended design, or kept by an explicit user decision. Then its markers are removed and its register entry is updated.

## User stories addressed

Resolves the real-desktop verification, bundle budget, and system-map compromise across all v0.8.0 user stories (1–35).
