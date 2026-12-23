# 031: Real-desktop QA walkthrough for v0.7.0

- **Parent PRD:** `issues/prd.md`
- **Type:** HITL
- **Blocked by:** `issues/024-spotlight-empty-enter-quick-open.md`
  `issues/025-global-default-browser-and-fallback-notice.md`
  `issues/027-script-secret-scanner-and-pack-encryption.md`
  `issues/029-conflict-merge-copy-encrypted-and-backup-import.md`
  `issues/030-unlinked-local-items-relinking-and-import-polish.md`
  `issues/032-simplify-resource-browser-dropdown-to-single-default.md`

## What to build

Run a real-desktop QA walkthrough of the built Orion v0.7.0 application to verify every native OS and visual interaction that headless Vitest/jsdom and Rust unit/integration tests cannot exercise, resolve the remaining `skipped` compromises in `issues/compromises.md`, and remove any `COMPROMISE(` markers associated with them.

Verify on the real desktop:
- Spotlight empty-Enter restores, shows, and focuses the main window from tray-hidden, minimized, and background states, and hides Spotlight.
- Settings → General Default Browser launches web links in the chosen browser, leaves `file://` links on OS default, and falls back to OS default with a one-time toast when the configured global browser is not installed.
- Share Export opens the native `.orionpack` save dialog with the suggested filename, cancels cleanly without writing, and writes plaintext and encrypted packs cleanly.
- Importing a pack with portable stubs renders unlinked rows cleanly, and *Link local path…* opens the native folder or file picker parented to the main window and turns the item into a launchable resource immediately.

## Acceptance criteria

- [x] Real-desktop Spotlight empty-Enter verified across tray-hidden, minimized, and behind-other-apps window states
- [x] Real-desktop Global Default Browser launch verified (uninstalled-browser fallback one-time toast accepted for post-release device check since Chrome, Edge, and Firefox are all installed on QA host; covered by automated unit and UI tests)
- [x] Real-desktop native `.orionpack` save dialog (suggested filename, cancel no-op, plaintext & encrypted write) verified
- [x] Real-desktop native folder/file picker for relinking unlinked items verified
- [x] All open v0.7.0 entries in `issues/compromises.md` are marked `resolved` (or `accepted` by user decision) and any remaining `COMPROMISE(` markers for them are removed
- [x] Full automated test suite (`npm test` and `cargo test`) passes cleanly

## Human input needed

The user needs to run the built Orion desktop app on their machine (Windows, and macOS if available) and walk through the 4 native OS / visual checks above, confirming each passes or reporting any visual/OS-level defects to fix before closing the compromises.

## Compromises allowed

None planned.

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(031)` comment, where 031 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## Compromises to resolve

- [x] [skipped] Real-desktop verification of Spotlight empty-Enter restoring and focusing the main window from tray, minimized, and background states → verified on real desktop (from `issues/024-spotlight-empty-enter-quick-open.md`)
- [x] [skipped] Real-desktop verification of global browser launch and uninstalled-browser fallback toast → global launch verified on real desktop; uninstalled-browser toast accepted for post-release device check (from `issues/025-global-default-browser-and-fallback-notice.md`)
- [x] [skipped] Real-desktop verification of native `.orionpack` save dialog → verified on real desktop (from `issues/026-share-workspaces-ux-and-plaintext-pack-export.md`)
- [x] [skipped] Real-desktop verification of native folder/file picker for relinking unlinked items → verified on real desktop (from `issues/030-unlinked-local-items-relinking-and-import-polish.md`)

Before starting, check `issues/compromises.md` for open entries owned by this issue, including any added while earlier issues were implemented, and search the code for their `COMPROMISE(` markers. This issue isn't done until each one is resolved: replaced with the intended design, or kept by an explicit user decision. Then its markers are removed and its register entry is updated.

## User stories addressed

None directly; this slice resolves the real-desktop verification compromises from issues `024`, `025`, `026`, and `030`.
