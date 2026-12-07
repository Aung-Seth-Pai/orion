# 014: Refresh system map, verify budgets, and run desktop QA

- **Parent PRD:** `issues/prd.md`
- **Type:** HITL
- **Blocked by:**
  - `issues/004-fix-windows-shell-free-launchers.md`
  - `issues/005-harden-csp-and-rust-backup-save.md`
  - `issues/006-mask-env-var-values-in-modal.md`
  - `issues/011-extract-timers-backup-settings-and-finish-commands-split.md`
  - `issues/013-extract-settings-data-tab-and-finalize-shell.md`
  - `issues/015-pin-app-timer-behavior.md`

## What to build

Close out the improvement pass with final verification and human desktop QA: update `docs/system-map.md` to reflect the new backend and Settings deep modules and newly written characterization/security tests, verify every non-functional budget (`N1`–`N4`), confirm every compromise in `issues/compromises.md` is closed and zero `COMPROMISE(` markers remain, and walk through the real-desktop checks (`E7` and `E9`) that automated headless tests cannot cover.

See `issues/prd.md` (Phase 5 — Cleanup, System Map Refresh, and Verification) and `docs/expectations.md` (`E7`, `E9`, `N1`–`N4`).

## Acceptance criteria

- [x] `docs/system-map.md` is updated to the current commit, reflects the new deep modules and test citations, and passes `check_map.py` with zero errors or uncovered source files
- [x] `expectations.py check` passes and every planned test file exists and passes in `npm test` / `cargo test`
- [x] Non-functional budgets verified against `docs/expectations.md`: `N1` JS bundle ≤ 300 KB raw / ≤ 90 KB gzip, `N2` build ≤ 15 s, `N3` deep-module sizing met, `N4` Windows + macOS CI green *(Windows checks green locally; macOS CI verified on push)*
- [x] Real-desktop QA confirms `E7` (close hides to tray, Spotlight global shortcut toggles search, frameless timer alert appears in notification corner without stealing focus) and `E9` (all 3 windows render properly across all 4 themes, Web Audio Pomodoro beep plays, and encrypted/plain backup export writes cleanly under the strict CSP)
- [x] Zero open entries remain in `issues/compromises.md` and zero `COMPROMISE(` markers remain in the codebase
- [x] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(014)` in the code wherever it lives in code *(none introduced)*

## Human input needed

Run the real Tauri desktop app locally (and optionally verify macOS if available) during a `/qa-plan` walkthrough to confirm:
1. Main, Spotlight, and Timer Alert windows render cleanly across themes under the new strict CSP (`E9`).
2. Pomodoro completion plays the Web Audio beep and shows the frameless alert in the notification corner without stealing focus (`E7`, `E9`).
3. Closing the main window hides to tray and Spotlight shortcut toggles search (`E7`).
4. Exporting an encrypted backup writes the file cleanly without wildcard `plugin-fs` permissions (`E9`), and opening a link with `&` (e.g. `?a=1&b=2`) + a folder with `&` works on Windows (`E8`).
5. Decide whether to remove the `(planned)` markers from `docs/expectations.md` after confirming every test pins its row.

## Compromises allowed

None planned.

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(014)` comment, where 014 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## Compromises to resolve

- [x] [skipped] Real-desktop visual rendering (all three windows, themes) and Web Audio Pomodoro beep verification under the new CSP → verified on real desktop during QA walkthrough (from `issues/005-harden-csp-and-rust-backup-save.md`)

Before starting, check `issues/compromises.md` for open entries owned by this issue, including any added while earlier issues were implemented, and search the code for their `COMPROMISE(` markers. This issue isn't done until each one is resolved: replaced with the intended design, or kept by an explicit user decision. Then its markers are removed and its register entry is updated.

## User stories addressed

- User story 7: As a desktop user, I want closing the main window to hide Orion to the system tray, the global shortcut to toggle Spotlight, and the frameless timer alert to appear in the OS notification corner without stealing focus (`E7`).
- User story 9: As a security-conscious user, I want Orion's webview to enforce a strict Content Security Policy and never hold wildcard write permission across my filesystem, while backup export still lets me choose a save location and write my backup file cleanly, so that the frontend attack surface is minimized (`E9`).
