# Expectations: Orion

What this codebase must keep doing, agreed with the user on 2026-12-07. Only the human changes this file, in an `/improve-codebase` or `/qa-plan` session. The Ralph loop reads it, and its guard stops any commit that breaks a pinned expectation.

## Behavior

| ID | Expectation | Relied on by | Decision | Pinned by | Notes |
|---|---|---|---|---|---|
| E1 | Encrypted `.json` backups (AES-256-GCM + Argon2id, `orionBackup: "encrypted"`, `formatVersion: 1`) and plaintext v1/v2 backups stay readable across Windows and macOS; a wrong password or damaged file fails before touching stored data | Cross-machine backup sharing | preserve | `src-tauri/tests/backup_contract.rs`, `src/components/ExportPasswordDialog.test.tsx` | Must keep opening `src-tauri/tests/fixtures/encrypted_backup.json` |
| E2 | Existing `data.db` SQLite databases (schema v0–v3) open and migrate cleanly without losing workspaces, resources, scripts, timers, tasks, env vars, or settings | Existing Orion installs | preserve | `src-tauri/tests/db_contract.rs` | `sqlite-vec` extension registration order must stay before `Connection::open` |
| E3 | All 44 Tauri IPC command names, input shapes, and `camelCase` JSON outputs stay identical | React frontend (`src/api/`) | preserve | `src-tauri/tests/commands_contract.rs` | Must not change when splitting `src-tauri/src/commands.rs` |
| E4 | Cross-platform scripts remain stored, visible, editable, and explicitly inert with a reason rather than deleted; unavailable browsers fall back to system default | Windows ↔ macOS backups | preserve | `src/utils/platform.test.ts`, `src-tauri/tests/platform_contract.rs` | |
| E5 | SettingsView's four tabs (General, Modules, AI Search, Data) preserve debounced path saves (flush on Enter/unmount), Spotlight shortcut rollback on conflict, theme switching, and backup export/restore flows | Daily app configuration | preserve | `src/components/__tests__/SettingsView.characterization.test.tsx` | 2026-12-28 (`/qa-plan`): restored to `preserve` after v0.8.0 added the `Modules` tab and relocated Default IDE Command & Custom Interpreters into the Automation & Developer Tools module card. |
| E6 | Per-workspace timers keep ticking across workspace switches; Pomodoro completion logs time, triggers beep, and requests the alert window | Focus workflow | preserve | `src/components/__tests__/App.timer.characterization.test.tsx` | |
| E7 | Closing the main window hides to system tray; Spotlight global shortcut toggles search; frameless timer alert appears in the OS notification corner without stealing focus | Native desktop UX | preserve | manual | Verified on real OS desktop in QA plan |
| E8 | On Windows, opening default-browser URLs and fallback IDE commands must not pass user URLs or paths through `cmd /C` shell parsing (URLs with `&` and paths like `C:\Projects\R&D` open safely without command injection) | Link & folder launching on Windows | fix-bug | `src-tauri/tests/windows_launcher_security.rs` | Replaces `cmd /C start` and unsafe `cmd /C` fallback with shell-free OS launch / safe argument handling |
| E9 | Tauri webview enforces a non-null Content Security Policy in `tauri.conf.json` and `capabilities/default.json` does not grant wildcard `fs:allow-write-text-file` (`path: "**"`) | App security perimeter | fix-bug | `src-tauri/tests/security_config.rs` | Backup save uses dialog-scoped write or Rust-side write; UI/themes/Web Audio must still work under CSP |
| E10 | Environment variable values in `EnvVarsModal` are masked by default with a per-row Show/Hide eye toggle | Individual privacy / screen sharing | may-change | `src/components/__tests__/EnvVarsModal.test.tsx` | SQLite storage stays plaintext as agreed; only backups are encrypted |

## Non-functional

| ID | Expectation | Baseline (measured) | Budget | Measured by | Decision | Pinned by |
|---|---|---|---|---|---|---|
| N1 | Frontend production JS bundle size | 259.0 KB raw / 76.8 KB gzip (2026-12-07, Windows); 306.12 KB raw / 87.34 KB gzip (2026-12-28, v0.8.0) | ≤ 320 KB raw (≤ 90 KB gzip) | `npm run build` | preserve | manual | 2026-12-28 (`/qa-plan`): user accepted 306.12 KB raw (gzip 87.34 KB remains under 90 KB) and raised raw budget to ≤ 320 KB. |
| N2 | Frontend typecheck and build time | 5.5 s (2026-12-07, Windows) | ≤ 15 s | `npm run build` | preserve | manual |
| N3 | Cohesive deep-module structure (no god files, no shallow over-fragmentation) | `commands.rs`: 4,878 lines; `SettingsView.tsx`: 1,049 lines (2026-12-07) | Domain-aligned deep modules (each cohesive Rust domain module ≤ ~700 prod lines where practical; 3 tab components for Settings) | Code review / line count | may-change | manual |
| N4 | Cross-platform CI health (`tsc`, `vitest`, `cargo test --lib`, `cargo clippy -- -D warnings`) | Green on Windows + macOS (2026-12-07) | 100% green on both Windows and macOS on every PR | `.github/workflows/ci.yml` | preserve | manual |

