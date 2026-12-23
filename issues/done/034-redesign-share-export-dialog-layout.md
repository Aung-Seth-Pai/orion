# 034: Redesign Share Export dialog layout, script warning placement, and visual hierarchy

- **Parent PRD:** `issues/prd.md`
- **Type:** AFK
- **Blocked by:** None, can start immediately

## What to build

In `src/components/ShareExportDialog.tsx`, real-desktop QA identified three layout and visual clarity issues:

1. **Detached script secret-scan warning:** Currently the `"Possible personal paths or secrets in scripts"` warning box renders below the **Tasks** checkbox, visually separated from the **Scripts** checkbox that controls it.
2. **Cluttered Local folders & files radios:** Currently *Local folders & files* renders three tall boxed radio cards, pushing the dialog into a long vertical scroll and burying *Encrypt with password*.
3. **Flat wall of text:** Sections and controls lack clear visual separation and scannable icons/indicators, forcing users to read every line of prose to understand the form.

Update `ShareExportDialog.tsx` so that:
- The script secret-scan warning box is **nested directly beneath the `Scripts` checkbox** (visually attached/indented under it, appearing/disappearing right below `Scripts` when toggled).
- The **Workspaces** checklist remains expanded as-is (do not collapse it).
- **Local folders & files** uses a compact **3-way segmented control** (`Portable stubs` | `Full paths` | `Exclude`) with a single concise description line beneath it explaining the currently selected mode (preserving accessible radio/radiogroup semantics or equivalent keyboard/screen-reader accessibility).
- Distinct visual section grouping/separation (subtle grouped surfaces/dividers) and scannable Lucide icons/indicators are used across sections and options (e.g. Workspaces, Scripts, Env var keys, Tasks, Local folders & files, Encryption) so the dialog is immediately readable at a glance without clutter.
- All existing export defaults (Scripts ✓, Env var keys ✓, Tasks ✗, Portable stubs selected, optional password encryption off), secret-scan refresh behavior, cancel handling, and IPC payload contracts remain unchanged.

## Acceptance criteria

- [x] When `scan_pack_export` returns warnings and `Scripts` is checked, the warning banner renders directly beneath the `Scripts` checkbox (before `Environment variable keys` and `Tasks`), and disappears when `Scripts` is unchecked
- [x] The workspace multi-select checklist remains expanded and functional
- [x] *Local folders & files* renders as a compact 3-way segmented control (`Portable stubs`, `Full paths`, `Exclude`) showing one concise caption for the active choice, and still switches `localPathMode` cleanly
- [x] Visual section separation and scannable icons are present across the dialog groups using design-system tokens (no raw colors; passes `src/styles/no-raw-colours.test.ts`)
- [x] Regression tests in `src/components/ShareExportDialog.test.tsx` verify that the script warning appears directly after the `Scripts` checkbox (before `Tasks`) — failing before the fix — and that the 3-way local path control switches modes and preserves all defaults and encryption behavior
- [x] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(034)` in the code wherever it lives in code

## Compromises allowed

None planned.

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(034)` comment, where 034 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## User stories addressed

- User stories 32–45: Clear, scannable Share Workspaces export UX with inline non-blocking script warnings tied directly to the Scripts toggle.
