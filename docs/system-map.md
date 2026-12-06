# System map: Orion

Map of commit: `7c0f55a84ea9` · 2026-12-07 · maintained by /qa-plan, checked by check_map.py

## Overview

Orion is a local-first desktop workspace launcher and focus timer for Windows and macOS, built on Tauri v2 (React/TypeScript frontend + Rust/SQLite backend). It runs three webview windows (`main`, `spotlight`, `alert`) backed by a tray icon and a global shortcut. All user data lives in a single local SQLite database (`data.db`, including `sqlite-vec` embeddings) in the OS app data directory, with optional password-encrypted JSON backups and locally cached MiniLM weights.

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
  ipc-api -->|Tauri invoke| commands
  app-runtime --> db
  app-runtime --> platform
  commands --> db
  commands --> platform
  commands --> ai
  commands --> crypto
  db --> sqlite[(data.db)]
  ai --> model[(MiniLM cache)]
```

Frontend code never touches the filesystem or OS directly except via Tauri plugins (`plugin-dialog`, `plugin-fs`, `plugin-clipboard-manager`, `plugin-notification`, `plugin-updater`). Every OS-specific Rust call goes through `platform`.

## User story paths

- **US1 Manage workspaces & resources:** `workspace-ui` → `ipc-api` → `commands` validates & persists via `db` → background embedding via `ai`
- **US2 Launch resource or run script:** `workspace-ui` or `Spotlight` → `ipc-api` → `commands` loads record & env vars from `db` → `platform` spawns browser, file manager, terminal, IDE, or script interpreter
- **US3 Focus timer & alert:** `frontend-shell` ticks per-workspace timers → `commands` logs session to `db` → `app-runtime` shows frameless `alert` window & fires native toast
- **US4 Global quick search:** OS hotkey → `app-runtime` shows `Spotlight` → `ipc-api` → `commands` runs scoped SQL or `/ai` vector KNN via `ai` + `db`
- **US5 Encrypted backup export/import:** `settings-and-overlays` collects password → `ipc-api` → `commands` + `crypto` encrypts/decrypts JSON envelope → atomic SQLite replacement in `db`

## Modules

### app-runtime: Tauri lifecycle, windows, tray, global shortcut, and timer alert

**Files:** `src-tauri/src/lib.rs`, `src-tauri/src/main.rs`, `src-tauri/build.rs`, `src-tauri/src/tray.rs`, `src-tauri/src/alert.rs`

**Contract**
- enforces single instance, initializes SQLite before building `main`, `spotlight`, and `alert` windows, and hides `main` to tray on close: unverified
- registers the stored Spotlight shortcut at startup and falls back to the platform default if registration fails: unverified
- `show_timer_alert` rejects text >200 chars, parks the frameless `alert` window in the platform notification corner without stealing focus, and stores `PendingAlert` so mount never misses an event: unverified

**Side effects:** registers OS global shortcut and system tray icon, reads/writes app logs, migrates legacy `com.orion.cockpit` DB files on first run, mutates window visibility/position
**Depends on:** db, platform, commands · **Used by:** ipc-api (entry point)
**Not covered by tests:** startup race conditions, shortcut conflict fallback, window sizing on scaled displays, alert corner placement
**If it breaks:** app quits instead of hiding to tray or hangs at launch → `lib.rs`; hotkey dead → `tray.rs`; timer alert blank or off-screen → `alert.rs`

### commands: monolithic IPC handler for all 44 backend commands and shared models

**Files:** `src-tauri/src/commands.rs`, `src-tauri/src/models.rs`

**Contract**
- validates and executes CRUD, drag-reorder, search (`/ws`, `/link`, `/folder`, `/script`, `/ai`), duplicate/similarity suggestions, timer logging/reset, settings, tasks, env vars, and script execution off the async runtime: unverified (inline Rust unit tests exist in `commands.rs`, not yet in `src-tauri/tests/`)
- `launch_resource` restricts links to `http://`, `https://`, or `file://` without `"` or NUL, falls back to system default browser for other-platform apps, and spawns folders in file manager, terminal, or configured IDE: unverified
- `execute_script` writes a UUID temp file, injects workspace env vars (plus `WSLENV` for WSL), enforces a timeout and 64 KB output cap, and removes the temp file afterwards: unverified
- `export_all_data` / `import_data` round-trip all tables, drop orphaned rows, clear `vec_items`, and report cross-platform unrunnable scripts atomically inside a SQLite transaction: unverified

**Side effects:** reads/writes SQLite via `db`, spawns external OS processes and temp files, spawns background embedding tasks, triggers OS autostart and notifications
**Depends on:** db, platform, ai, crypto, app-runtime · **Used by:** ipc-api, app-runtime
**Not covered by tests:** external integration tests in `src-tauri/tests/`; real process execution and Windows `cmd /C` edge cases
**If it breaks:** IPC validation or CRUD errors → `commands.rs`; JSON field mismatch with TypeScript → `models.rs`

### db: SQLite database setup, versioned migrations, and vector extension

**Files:** `src-tauri/src/db.rs`

**Contract**
- registers the static `sqlite-vec` auto-extension once per process before opening `data.db` with WAL mode, foreign keys ON, and 5s busy timeout: unverified (inline Rust unit tests in `db.rs`)
- converges both fresh and older databases to `SCHEMA_VERSION` 3 (`workspaces.timer_reset_at`, `vec_items` 384-dim virtual table, unconstrained `automation_scripts.script_type`) without data loss: unverified (inline Rust unit tests in `db.rs`)

**Side effects:** creates app data directory and `data.db` / WAL files on disk, registers process-wide SQLite auto-extension
**Depends on:** ai · **Used by:** app-runtime, commands
**Not covered by tests:** concurrent multi-process access, corrupted DB recovery, disk-full handling
**If it breaks:** `vec0` missing errors → extension registration order in `db.rs`; migration failure on upgrade → `apply_versioned_migrations`

### platform: OS-specific surface for Windows and macOS

**Files:** `src-tauri/src/platform/mod.rs`, `src-tauri/src/platform/windows.rs`, `src-tauri/src/platform/macos.rs`

**Contract**
- exposes platform capabilities (`RUNNABLE_SCRIPT_TYPES`, `PREFERRED_APPS`, labels, `DEFAULT_SPOTLIGHT_SHORTCUT`) and explains why other-platform or unknown script types cannot run locally: unverified (inline Rust unit tests in `platform/`)
- converts absolute native file paths into percent-encoded `file://` URLs and translates Windows paths and `WSLENV` for WSL scripts: unverified (inline Rust unit tests in `platform/`)
- spawns browsers, file managers, terminals, IDEs, and script interpreters; on Windows, `open_url_default` and `spawn_ide` fallback currently pass arguments through `cmd /C` (known shell-metacharacter bug): unverified

**Side effects:** spawns OS processes (`explorer.exe`, `wt`, `cmd`, `/usr/bin/open`, browsers, interpreters), reads `LOCALAPPDATA`, `APPDATA`, `HOME`, `PATH`, `WSLENV`
**Depends on:** nothing · **Used by:** app-runtime, commands
**Not covered by tests:** URLs/paths containing `&`, `|`, `^`, `%` on Windows `cmd /C`; browser discovery when custom paths exist
**If it breaks:** link/IDE/folder fails to open or truncates at `&` → `windows.rs` or `macos.rs`; wrong script types offered → `platform/mod.rs`

### ai: local CPU sentence embeddings via MiniLM and candle

**Files:** `src-tauri/src/ai.rs`

**Contract**
- downloads `all-MiniLM-L6-v2` weights from Hugging Face into local app data with serialized locking, HTTP Range resume, `.part` atomic rename, and minimum file-size checks: unverified (inline Rust unit tests in `ai.rs`)
- loads the model once into a `OnceLock` and produces 384-dim L2-normalized `f32` vectors truncated to 256 tokens; `remove_model` deletes cached files on disk: unverified (inline Rust unit tests in `ai.rs`)

**Side effects:** HTTPS downloads from `huggingface.co`, reads/writes/deletes ~90 MB cache files on disk, allocates resident CPU model memory
**Depends on:** nothing · **Used by:** commands, db
**Not covered by tests:** network timeout/corrupt partial recovery under integration harness; model inference tests are `#[ignore]`d by default
**If it breaks:** `/ai` search or download fails → `ai.rs`; vector dimension error → `EMBEDDING_DIM` vs `db.rs`

### crypto: password-based backup encryption and decryption

**Files:** `src-tauri/src/crypto.rs`

**Contract**
- encrypts JSON backups with AES-256-GCM and Argon2id (64 MiB, 3 iterations, parallelism 1), binding the header as AAD and zeroizing derived keys: unverified (inline Rust unit tests in `crypto.rs`)
- detects encrypted envelopes via `orionBackup == "encrypted"`, rejects tampered headers/ciphertext or excessive KDF parameters above safety ceilings, and returns a deliberately ambiguous wrong-password/damaged error: unverified (inline Rust unit tests in `crypto.rs`)

**Side effects:** reads OS CSPRNG (`getrandom`)
**Depends on:** nothing · **Used by:** commands
**Not covered by tests:** external integration tests in `src-tauri/tests/`
**If it breaks:** encrypted backup fails to open or fails cross-platform → `crypto.rs`

### frontend-shell: React entry point, window router, and global timer engine

**Files:** `src/main.tsx`, `src/App.tsx`, `src/types.ts`, `src/utils/version.ts`, `src/utils/notify.ts`, `vite.config.ts`

**Contract**
- applies cached theme and loads platform metadata before first render, then routes by webview label to `Spotlight`, `TimerAlert`, or `MainShell`: unverified
- runs a single 250 ms timer ticker across all workspaces, logs completed or stopped sessions to Rust, triggers beep + alert window + native toast on Pomodoro completion, and syncs workspace CRUD with optimistic rollback: unverified

**Side effects:** reads/writes `localStorage`, schedules `setInterval`/`setTimeout`, plays Web Audio beep, listens for `orion-select-workspace` Tauri events, invokes OS notifications
**Depends on:** ipc-api, workspace-ui, settings-and-overlays, frontend-utils · **Used by:** nothing (entry point)
**Not covered by tests:** entire `App.tsx` timer lifecycle, Pomodoro completion, optimistic delete/rename/reorder rollback, `notify.ts` error reporting
**If it breaks:** timers stop ticking or double-log → `App.tsx`; missing Pomodoro sound/alert → `notify.ts`; wrong window rendered → `App.tsx`

### ipc-api: typed TypeScript wrappers for Tauri commands

**Files:** `src/api/`

**Contract**
- exposes typed async functions matching every Rust `#[tauri::command]` payload and return shape: unverified
- `exportBackupToFile` opens a native `.json` save dialog before invoking `export_all_data` and writing via `plugin-fs`: unverified

**Side effects:** Tauri IPC calls, opens native save dialog, writes backup text files via `@tauri-apps/plugin-fs`
**Depends on:** frontend-shell (types) · **Used by:** frontend-shell, workspace-ui, settings-and-overlays
**Not covered by tests:** payload serialization mismatches, cancelled save dialog flow, write failures
**If it breaks:** command name or parameter mismatch errors → `src/api/*.ts` vs `commands.rs`

### workspace-ui: sidebar, resources, scripts, tasks, timer widget, and env vars modal

**Files:** `src/components/Sidebar.tsx`, `src/components/ResourcesPanel.tsx`, `src/components/ResourceSuggestions.tsx`, `src/components/ScriptsSection.tsx`, `src/components/TasksSection.tsx`, `src/components/TimerWidget.tsx`, `src/components/PomodoroHairline.tsx`, `src/components/EnvVarsModal.tsx`, `src/components/ConstellationMark.tsx`

**Contract**
- `Sidebar` renames workspaces on Enter or double-click, trims input, cancels on Escape/blank/unchanged, and disables drag while editing (`src/components/Sidebar.test.tsx::commits a new name on Enter`, `src/components/Sidebar.test.tsx::abandons the edit on Escape`, `src/components/Sidebar.test.tsx::stops the row being draggable while it is being edited`)
- `ResourceSuggestions` distinguishes exact duplicates from keyword/semantic resemblances, formats `file://` URLs as native paths, and emits clicked items (`src/components/ResourceSuggestions.test.tsx::states an exact duplicate as a fact, naming where it lives`, `src/components/ResourceSuggestions.test.tsx::hands back the suggestion that was clicked, so the caller can jump to it`)
- `PomodoroHairline` renders only while a pomodoro runs, clamps width to 0–100%, and stays hidden from assistive tech (`src/components/PomodoroHairline.test.tsx::renders nothing when no pomodoro is running`, `src/components/PomodoroHairline.test.tsx::clamps rather than overflowing the window`)
- `ResourcesPanel`, `ScriptsSection`, `TasksSection`, `TimerWidget`, and `EnvVarsModal` manage CRUD, drag-reorder, script execution output, clipboard copy, and env vars (currently unmasked): unverified

**Side effects:** invokes `ipc-api`, writes to OS clipboard, shows native confirm dialogs
**Depends on:** ipc-api, frontend-utils · **Used by:** frontend-shell
**Not covered by tests:** `ResourcesPanel`, `ScriptsSection`, `TasksSection`, `TimerWidget`, `EnvVarsModal`, workspace creation/deletion/reordering in `Sidebar`
**If it breaks:** resource/script/task UI broken or stale → corresponding component in `src/components/`; env secrets visible on screen → `EnvVarsModal.tsx`

### settings-and-overlays: settings tabs, backup dialogs, Spotlight, and TimerAlert

**Files:** `src/components/SettingsView.tsx`, `src/components/ExportPasswordDialog.tsx`, `src/components/ShortcutInput.tsx`, `src/components/ThemePicker.tsx`, `src/components/Spotlight.tsx`, `src/components/TimerAlert.tsx`

**Contract**
- `ExportPasswordDialog` defaults to encrypted export, requires matching non-empty passwords, warns on plaintext export, masks passwords by default, and cancels on Escape (`src/components/ExportPasswordDialog.test.tsx::offers encryption by default`, `src/components/ExportPasswordDialog.test.tsx::will not export until the two passwords match`, `src/components/ExportPasswordDialog.test.tsx::warns plainly when encryption is turned off, and sends no password`)
- `SettingsView` manages General settings (autostart, shortcut, IDE/interpreter paths, Pomodoro length, theme, updater), AI Search model setup/removal, and Data export/import with encrypted-file detection: unverified
- `Spotlight` debounces scoped searches, navigates with keyboard, executes or opens selected items, and hides on Escape; `TimerAlert` loads pending/emitted alerts and auto-dismisses after 8s: unverified

**Side effects:** triggers debounced settings writes, native file pickers, auto-updater checks, Tauri window events (`emitTo`/`listen`), document body transparency override
**Depends on:** ipc-api, frontend-utils · **Used by:** frontend-shell
**Not covered by tests:** all of `SettingsView.tsx` (1,049 lines), `Spotlight.tsx`, `TimerAlert.tsx`, `ShortcutInput.tsx`, `ThemePicker.tsx`
**If it breaks:** settings lost on tab switch or import broken → `SettingsView.tsx`; quick search stuck → `Spotlight.tsx`; alert stuck open → `TimerAlert.tsx`

### frontend-utils: pure helpers for platform info, paths, reorder, themes, and constellations

**Files:** `src/utils/platform.ts`, `src/utils/paths.ts`, `src/utils/reorder.ts`, `src/utils/theme.ts`, `src/utils/constellation.ts`, `design/mark.js`

**Contract**
- `platform` adopts backend `PlatformInfo`, keeps fallback on error/malformed payloads, computes script runnability/labels, and formats shortcuts per OS (`src/utils/platform.test.ts::adopts what the backend reports`, `src/utils/platform.test.ts::follows the platform, not the stored type list`, `src/utils/platform.test.ts::uses glyphs with no separator on a Mac`)
- `displayTarget` converts `file://` drive, UNC, and POSIX URLs back to readable paths while preserving web URLs and malformed escapes (`src/utils/paths.test.ts::turns a drive-letter file URL back into a native path`, `src/utils/paths.test.ts::shows a POSIX path with forward slashes, on either platform`)
- `moveItem` reorders arrays immutably without dropping items (`src/utils/reorder.test.ts::moves an item downwards to the target's position`, `src/utils/reorder.test.ts::preserves every item, so a reorder can never drop one`)
- `theme` validates and persists the 4 shipped themes (`graphite` default) and `constellation` stays bit-for-bit aligned with `design/mark.js` (`src/utils/theme.test.ts::puts the theme on the document element`, `src/utils/constellation.parity.test.ts::produces the same geometry for the same seed`)

**Side effects:** reads/writes `localStorage` (`orion.theme`), sets `data-theme` on `document.documentElement`, calls `get_platform_info` IPC once
**Depends on:** nothing · **Used by:** frontend-shell, workspace-ui, settings-and-overlays
**Not covered by tests:** `useDragReorder` DOM drag-and-drop hook events
**If it breaks:** garbled file paths → `paths.ts`; wrong OS labels/shortcuts → `platform.ts`; theme flashes on startup → `theme.ts`
