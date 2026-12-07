# Orion Hardening, Safety Net, and Deep-Module Refactor

## Problem Statement

Orion works well day-to-day as a local-first desktop workspace launcher and focus timer, and several foundational layers (SQLite migrations, backup encryption, OS platform isolation, design tokens) are already solid. However, four concrete problems make the codebase risky to trust and hard to maintain — especially for a maintainer new to Rust, Tauri, and React:

1. **Windows command-handling & webview security gaps:** Opening a default-browser link on Windows invokes `cmd /C start`, and the IDE fallback invokes `cmd /C`. Because `cmd.exe` interprets `&`, `|`, and `^` as shell operators, ordinary URLs with query parameters (such as `?a=1&b=2`) or folder paths containing `&` (such as `C:\Projects\R&D`) can break or execute unintended commands. Separately, the Tauri configuration disables Content Security Policy (`csp: null`) while granting the frontend wildcard write access to any text file on disk.
2. **Two monolithic god files where bugs keep clustering:** The backend command handler has grown to 4,878 lines (all 44 IPC commands plus tests in one file, accounting for 19 commits and 5 bug fixes — the #1 churn hotspot), and the Settings screen is 1,049 lines (all three tabs, updater, and backup dialogs in one component, accounting for 14 commits and 4 bug fixes — the #3 hotspot).
3. **No automated tests on the primary UI screens:** Although utilities, theme contrast, and small widgets have 155 passing tests, none of the main interactive views — especially Settings and the global Pomodoro/stopwatch timer engine — have automated tests. Refactoring those views without a safety net risks silent regressions.
4. **Unmasked secrets in the UI:** Workspace environment variables (API tokens, database URIs) display verbatim in plain text the moment the Environment Variables modal opens, exposing credentials on screen or during screen-sharing.

## Solution

Harden Orion's security perimeter and break up its two largest god files into **cohesive, deep domain modules** without breaking any existing user data, backup compatibility, or cross-platform behavior.

After this work:
- Windows URL and IDE launching will be immune to shell metacharacter parsing, the webview will enforce a strict Content Security Policy, and backup file saving will no longer require wildcard disk-write permission from the frontend.
- Environment variable values will be masked by default in the UI with a per-row reveal/hide toggle.
- The backend command layer and Settings UI will be organized into deep, self-contained domain modules (avoiding both god files and shallow over-fragmentation), backed by a boundary characterization test suite that runs on both Windows and macOS.
- Everything users already rely on — encrypted and plaintext backups across Windows/macOS, existing SQLite databases, all 44 IPC command contracts, cross-platform inert scripts, Settings flows, timers, Spotlight, and tray behavior — will deliberately stay the same, as recorded in `docs/expectations.md`.

## User Stories

### Preserved Behavior (Safety Net)

1. As an Orion user moving setups between Windows and macOS, I want encrypted JSON backups (AES-256-GCM + Argon2id, format version 1) and plaintext v1/v2 backups to continue importing and exporting identically, and wrong passwords or damaged files to fail before touching stored data, so that I never lose my workspaces or secrets (`E1`).
2. As an existing Orion user upgrading the app, I want existing SQLite databases (schema versions 0 through 3) to open and migrate cleanly with `sqlite-vec` registered before opening any connection, so that none of my workspaces, resources, scripts, timers, tasks, env vars, or settings are lost (`E2`).
3. As the React frontend, I want all 44 Tauri IPC command names, request shapes, and `camelCase` JSON response structures to remain unchanged while the Rust backend is reorganized, so that no UI action breaks (`E3`).
4. As a cross-platform user, I want scripts belonging to the other operating system to remain stored, visible, editable, and clearly marked unrunnable with an explanation (never deleted or translated), and unavailable preferred browsers to fall back to the system default, so that round-tripping setups between Windows and macOS stays lossless (`E4`).
5. As an Orion user configuring preferences, I want all three Settings tabs (General, AI Search, Data) — including debounced path saves that flush on Enter and unmount, Spotlight shortcut rebinding with rollback on conflict, theme switching, and backup export/import confirmation flows — to behave identically after Settings is restructured (`E5`).
6. As a user tracking focus time across projects, I want per-workspace stopwatch and Pomodoro timers to keep ticking while I switch workspaces, and Pomodoro completion to log the session, play the beep, and request the alert window, so that my time tracking stays reliable (`E6`).
7. As a desktop user, I want closing the main window to hide Orion to the system tray, the global shortcut to toggle Spotlight, and the frameless timer alert to appear in the OS notification corner without stealing focus (`E7`).

### Security, Privacy, and Maintainability Improvements

8. As a Windows user launching saved links or opening project folders in an IDE, I want URLs containing query parameters (`&`) and folder paths containing `&`, `|`, or `^` to open reliably without `cmd.exe` shell parsing, so that links never truncate and untrusted characters can never execute shell commands (`E8`).
9. As a security-conscious user, I want Orion's webview to enforce a strict Content Security Policy and never hold wildcard write permission across my filesystem, while backup export still lets me choose a save location and write my backup file cleanly, so that the frontend attack surface is minimized (`E9`).
10. As a user managing workspace API keys and secrets, I want environment variable values in the Environment Variables modal to be masked by default with a per-row Show/Hide toggle, so that secrets are not exposed casually on screen while keeping local SQLite storage simple (`E10`).
11. As a maintainer new to Rust and Tauri, I want the monolithic backend command file split into a small set of deep, domain-aligned modules behind a single re-exporting facade, so that each area is easy to read, reason about, and test without chasing logic across dozens of shallow files (`N3`).
12. As a maintainer new to React, I want the Settings view split into a thin tab shell and three cohesive, self-contained tab modules (General, AI Search, Data) where each tab owns its own state and IPC calls, so that changing one settings area cannot accidentally break another (`N3`).

## Implementation Decisions

### Guiding Design Principle: Deep Modules

Avoid both extremes: giant god files and shallow over-fragmentation. Every extracted module should hide meaningful domain logic behind a small, stable interface rather than splitting every function or button into its own file. No database schema changes are made (`SCHEMA_VERSION` stays at 3).

### Order of Work

Implementation slices must follow this exact dependency order:

1. **Phase 1 — Characterization Safety Net (blocks all production refactors):**
   - Expose thin, public-in-crate test seams on the Rust library boundary where needed so external integration tests can exercise database initialization, backup encryption/import, platform rules, and command domain logic without booting a Tauri window.
   - Add four Rust integration test suites pinning `E1` (backup encryption + round-trip + existing encrypted fixture), `E2` (schema v0–v3 migrations + vector table), `E3` (CRUD/search/timer/task/env-var/settings command contracts), and `E4` (cross-platform script/browser/path contracts).
   - Add two frontend characterization test suites pinning `E5` (SettingsView all three tabs, debounced save flush, shortcut rollback, encrypted/plain export and import flows) and `E6` (global timer engine in App: multi-workspace ticking, stop/log, Pomodoro completion + alert/beep trigger).
   - Every characterization test must pass on today's unmodified behavior before any production change begins.

2. **Phase 2 — Security and Privacy Fixes (independent, shippable PRs):**
   - **Windows shell-free launching (`E8`):** Replace `cmd /C start` in the Windows platform module with a direct shell-free OS launch (native `ShellExecuteW` or the `open` crate — no `cmd.exe` invocation), and remove unsafe `cmd /C` shell metacharacter parsing from the Windows IDE launcher fallback (e.g., resolving `.cmd`/`.bat` shims safely and rejecting/handling shell metacharacters without invoking `cmd` shell parsing on raw user paths). Keep the macOS platform module's existing shell-safe behavior intact. Pin with a dedicated Windows launcher security test suite.
   - **CSP and scoped backup saving (`E9`):** Move writing the exported backup file into a Rust command (using the user-chosen path from the save dialog, or opening the save dialog and writing from Rust directly) so the frontend no longer invokes `plugin-fs` to write arbitrary paths. Remove the wildcard `fs:allow-write-text-file` (`path: "**"`) capability grant. Enable a strict Content Security Policy in the Tauri config that permits Orion's bundled assets, Tailwind styles, and Web Audio without allowing arbitrary remote scripts or unsafe evaluation. Pin config invariants with an automated test and verify all three windows manually.
   - **Env var masking (`E10`):** Update the Environment Variables modal so stored values render masked by default (`••••••••`) with a per-row Show/Hide eye toggle (matching the existing password-toggle affordance in backup dialogs). Keep newly entered values easy to verify and keep SQLite storage plaintext. Pin with a dedicated modal test suite.

3. **Phase 3 — Backend Deep-Module Extraction (`E3`, `N3`):**
   - Convert the single commands module into a directory module whose facade (`mod`) re-exports every Tauri command, leaving the application builder's `invoke_handler` and all 44 frontend IPC contracts untouched.
   - Extract six deep, cohesive domain modules one slice at a time (each slice keeps CI green and leaves the app working):
     1. **Workspaces domain:** workspaces CRUD, tasks CRUD, environment variables CRUD, and the shared manual drag-reordering engine.
     2. **Resources domain:** resources CRUD, native path normalization, duplicate/similarity suggestions, and resource launching.
     3. **Scripts domain:** automation scripts CRUD, script execution engine, temp-file lifecycle, timeout, and output capping.
     4. **Search & AI domain:** scoped keyword search, semantic `/ai` KNN search, background vector indexing, full reindexing, and AI model status/removal.
     5. **Timers domain:** timer session logging, workspace time aggregation, reset, and native completion notifications.
     6. **Backup & Settings domain:** export, inspect, atomic replacement import, orphan pruning, import summary, `app_settings` CRUD, Spotlight shortcut update, and autostart control.
   - Move each domain's inline unit tests with its module while keeping the external integration characterization tests untouched.

4. **Phase 4 — Settings UI Deep-Module Extraction (`E5`, `N3`):**
   - Extract shared tiny form controls (`DebouncedPathInput`, `Toggle`) so tabs do not duplicate input mechanics, then extract three cohesive, self-contained tab components — **General**, **AI Search**, and **Data** — where each tab owns its own state, effects, IPC calls, and dialogs (Data owns export/import confirmation dialogs and unrunnable-script summary formatting).
   - Shrink the top-level Settings shell to tab navigation and layout framing, verified continuously by the `E5` characterization test suite.

5. **Phase 5 — Cleanup, System Map Refresh, and Verification:**
   - Remove every interim adapter/re-export residue left over from extraction.
   - Refresh `docs/system-map.md` (passing `check_map.py`) to reflect the new deep module structure.
   - Re-measure `N1`–`N4` baselines and complete a `/qa-plan` walkthrough covering desktop-only behaviors (`E7`) and visual/audio verification under the new CSP (`E9`).

### Interim States (Compromises to Track and Remove)

- **Dual-resident backend commands module:** During Phase 3, the commands facade temporarily holds both re-exports of already-extracted domain modules and the remaining unmoved functions. Removed by the final Phase 3 extraction slice (Backup & Settings) + Phase 5 cleanup.
- **Mixed-ownership SettingsView:** During Phase 4, the top-level Settings shell temporarily hosts extracted tab components alongside not-yet-extracted tabs. Removed by the final Phase 4 tab extraction slice (Data tab).
- **Backup export transition (if split across two PRs):** Keep the existing `export_all_data` command intact until the frontend switches to the Rust-backed file-save command and the wildcard `fs` capability is removed in the same or immediately following Phase 2 slice.

## Testing Decisions

- **Boundary-first characterization tests:** Every test interacts through a module's public interface (Rust library/DB/command boundary or rendered React component with mocked Tauri `invoke`), never private internal helpers, so tests remain valid while internals move between files.
- **Strict one-decision-kind-per-file separation:** Each pinning test file named in `docs/expectations.md` covers only one decision type (`preserve`, `fix-bug`, or `may-change`) so the expectation guard protects preserved behavior without blocking planned fixes.
- **Determinism:** Frontend timer characterization tests use Vitest fake timers (`vi.useFakeTimers`) so Pomodoro/stopwatch ticking runs deterministically in milliseconds; backend tests use fresh in-memory SQLite connections via the existing test connection helper (registering `sqlite-vec` first).
- **Prior art to follow:**
  - Frontend: existing Vitest + React Testing Library suites (using `vi.hoisted` + `vi.mock("@tauri-apps/api/core")` as in the platform utility tests, and accessible role/label queries as in the export password dialog and sidebar tests).
  - Backend: existing in-memory SQLite migration/command tests and the committed encrypted backup fixture test pattern.
- **Non-functional verification (`N1`–`N4`):**
  - `npm run build` checks TypeScript compilation, build time (`≤ 15 s`), and JS bundle size (`≤ 300 KB raw / ≤ 90 KB gzip`).
  - `npm test` runs all frontend unit and characterization suites.
  - `cargo test --lib` and `cargo clippy --lib --all-targets -- -D warnings` run on both Windows and macOS via GitHub Actions CI on every PR (and locally on any host with the platform linker installed).

## Out of Scope

- **Encrypting secrets at rest in SQLite:** Orion is an individual-use local app and exported backups are already AES-256-GCM encrypted; adding OS keychain or SQLCipher encryption for `data.db` is intentionally out of scope.
- **Splitting `ResourcesPanel`, `ScriptsSection`, or `App`:** Not needed in this pass (only adding the `App` timer characterization test safety net); revisit only if those areas become churn hotspots later.
- **Database schema migrations:** Schema stays at version 3.
- **New platforms or code signing:** Linux support and Apple notarization / macOS auto-updater remain out of scope.
- **Visual redesign or AI model changes:** Themes, constellation marks, backup envelope v1 format, and MiniLM embedding model stay untouched.

## Further Notes

### Risks and Mitigations

- **CSP breaking styles, icons, or Web Audio (`E9`):** Tailwind v4, inline SVG data or styles, and the Pomodoro `AudioContext` beep can silently fail if the CSP is overly restrictive. *Mitigation:* Explicitly test all three windows (`main`, `spotlight`, `alert`), theme switching, and the Pomodoro beep during manual QA right after enabling CSP.
- **Windows IDE `.cmd` shims (`E8`):** Tools like VS Code ship a `code.cmd` shim on Windows that direct `CreateProcess` does not always execute without resolving `.cmd` via `PATHEXT`. *Mitigation:* Resolve the executable via `PATHEXT` or invoke safely without passing unescaped user paths through `cmd /C` command-line parsing, and test with a folder path containing `&` and spaces.
- **Local Rust linking in restricted sandboxes:** Inside a restricted sandbox without Visual Studio `link.exe` on `PATH`, `cargo clippy --lib` verifies compilation and lints, while full `cargo test` linking runs on the developer's Windows terminal and in GitHub Actions CI (both Windows and macOS).

### Rollback Plan

Every phase ships as small, self-contained PRs that keep the app functional and CI green. Because there are no database schema or backup format changes, rolling back any individual PR requires only a standard `git revert` with zero data migration or user impact.

### Open Questions

- **Windows URL opener implementation (`E8`):** Prefer either the lightweight, widely audited `open` crate (which calls `ShellExecuteW` directly on Windows without `cmd.exe`) or a minimal direct `ShellExecuteW` call via `windows-sys` to keep dependency count tiny. Both satisfy `E8`; choose the cleaner option when implementing the `E8` issue.
