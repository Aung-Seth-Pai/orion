# 004: Eliminate Windows cmd /C shell parsing in URL and IDE launchers

- **Parent PRD:** `issues/prd.md`
- **Type:** AFK
- **Blocked by:** `issues/001-pin-backend-db-backup-platform-contracts.md`

## What to build

Fix `E8` in the Windows platform module so opening default-browser links and project folders in an IDE never passes untrusted or user-supplied URLs or paths through `cmd.exe /C` shell parsing. Ordinary URLs containing query parameters (such as `https://example.com/search?a=1&b=2`) and folder paths containing `&`, `|`, or `^` (such as `C:\Projects\R&D`) must open reliably without truncation or shell command injection, while keeping `.cmd`/`.bat` IDE shims (such as VS Code's `code.cmd`) working and leaving macOS behavior unchanged.

See `issues/prd.md` (Phase 2 — Security and Privacy Fixes, Further Notes) and `docs/expectations.md` (`E8`).

## Acceptance criteria

- [ ] Default-browser URL launching on Windows no longer invokes `cmd /C start`; it opens `http://`, `https://`, and `file://` URLs directly through Windows OS APIs without shell metacharacter interpretation
- [ ] Windows IDE launching handles direct `.exe` binaries and `PATHEXT`/`.cmd` shims safely without interpreting `&`, `|`, `^`, or `%` inside folder paths or IDE commands as `cmd.exe` command separators
- [ ] `src-tauri/tests/windows_launcher_security.rs` pins `E8` (regression tests verifying URLs with `&`/`|`/`^` and folder paths with `&` and spaces are handled safely and never build an unescaped `cmd /C` invocation)
- [ ] All preserved platform, DB, and backup tests from `001` remain green, and both Windows and macOS targets pass `cargo test --lib` and `cargo clippy --lib --all-targets -- -D warnings`
- [ ] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(004)` in the code wherever it lives in code

## Human input needed

Confirm the preferred Windows URL-opening mechanism before editing `Cargo.toml`:
1. **Option A (Recommended):** Add the lightweight, widely audited `open` crate (calls Win32 `ShellExecuteW` directly on Windows without `cmd.exe`).
2. **Option B:** Call Win32 `ShellExecuteW` directly via a minimal `windows-sys` dependency to avoid adding a higher-level crate.

The maintainer chooses Option A or B; once confirmed, implementation proceeds cleanly.

## Decisions

- **Windows URL-opening mechanism:** Approved **Option A** — add the `open` crate to `src-tauri/Cargo.toml` so Windows URL launching calls Win32 `ShellExecuteW` directly without `cmd.exe`. No further human input is needed; flipped `Type` to `AFK`.

## Compromises allowed

None planned.

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(004)` comment, where 004 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## User stories addressed

- User story 8: As a Windows user launching saved links or opening project folders in an IDE, I want URLs containing query parameters (`&`) and folder paths containing `&`, `|`, or `^` to open reliably without `cmd.exe` shell parsing, so that links never truncate and untrusted characters can never execute shell commands (`E8`).
