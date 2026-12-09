# 024: Spotlight empty-Enter quick-open

- **Parent PRD:** `issues/prd.md`
- **Type:** AFK
- **Blocked by:** None, can start immediately

## What to build

Add empty-Enter quick-open to the Spotlight window so pressing Enter when the search input is empty (or contains only whitespace) opens and focuses the main Orion window and hides Spotlight, regardless of whether the main window is hidden in the tray, minimized, or behind other applications.

Typing a bare scope prefix such as `/ws ` must not count as empty and must do nothing on Enter. Add one short hint line beneath the existing filter tip explaining that Enter on an empty search opens Orion, leaving Spotlight's visual layout, search results, arrow navigation, and Escape behavior otherwise unchanged. Verify that the existing `show_main` command in Rust unminimizes, shows, and focuses the main window across all window states.

See `issues/prd.md` sections **Solution (Spotlight quick-open)**, **User Stories (1–9)**, **Implementation Decisions → Frontend (Spotlight)**, and **Testing Decisions → Frontend**.

## Acceptance criteria

- [ ] Pressing Enter in Spotlight with an empty or whitespace-only query invokes `show_main` and hides Spotlight (`hide_spotlight`)
- [ ] Pressing Enter in Spotlight with a bare scope prefix (e.g., `/ws `) does not open the main window
- [ ] `show_main` unminimizes, shows, and focuses the main window whether it was hidden in the tray, minimized, or already visible behind other apps
- [ ] One short hint line appears beneath the existing filter tip explaining that Enter on an empty search opens Orion; no button, new hotkey, or recents list is added
- [ ] Existing Spotlight search, results selection, arrow navigation, and Escape behavior remain unchanged
- [ ] Tests cover empty Enter, whitespace-only Enter, bare scope prefix Enter, and existing keyboard navigation through the component's external behavior
- [ ] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(024)` in the code wherever it lives in code

## Compromises allowed

- [skipped] Real-desktop verification of main window restore/focus from tray, minimized, and background states instead of automated desktop UI testing → resolved in `issues/031-real-desktop-qa-walkthrough-v070.md`

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(024)` comment, where 024 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## User stories addressed

- User story 1: As an Orion user, I want to press Enter in an empty Spotlight to open the main window, so that I can reach my dashboard with the shortcut I already know.
- User story 2: As an Orion user whose main window is hidden in the tray, I want empty-Enter to show and focus it, so that I never have to hunt for the tray icon.
- User story 3: As an Orion user whose main window is minimized, I want empty-Enter to restore and focus it, so that the behaviour is the same in every window state.
- User story 4: As an Orion user whose main window is already visible behind other apps, I want empty-Enter to bring it to the front, so that it is actually usable.
- User story 5: As an Orion user, I want Spotlight to hide once the main window opens, so that the two don't overlap.
- User story 6: As an Orion user who typed only spaces, I want Enter to still open Orion, so that stray whitespace doesn't break the shortcut.
- User story 7: As an Orion user who typed a bare scope filter such as "/ws ", I want Enter to do nothing, so that a half-typed search never unexpectedly switches windows.
- User story 8: As an Orion user, I want a short hint below the filter tip explaining empty-Enter, so that I discover the feature without documentation.
- User story 9: As an Orion user, I want Spotlight's search, results, arrow navigation and Escape to behave exactly as before, so that the new feature costs me nothing.
