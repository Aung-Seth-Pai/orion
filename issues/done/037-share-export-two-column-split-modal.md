# 037: Redesign Share Export dialog as a two-column split modal

- **Parent PRD:** `issues/prd.md`
- **Type:** AFK
- **Blocked by:** None, can start immediately

## What to build

In `src/components/ShareExportDialog.tsx`, real-desktop QA of the single-column layout from issue `034` found that stacking Workspaces, Include options (with the nested script secret warning), Local folders & files, and Encryption vertically inside a narrow modal still forces vertical scrolling and clips the top of the Workspaces list when 5+ workspaces or script warnings are present. Nested bordered boxes also feel heavy, and unstyled native white checkboxes clash with Orion's dark theme.

Redesign `ShareExportDialog.tsx` into a cleaner desktop **two-column split modal (Option A)**:
- **Wider two-column layout (`max-w-2xl`, ~680px):**
  - **Left column (~42%):** **Workspaces** list, expanded and independently scrollable when there are many workspaces, with the selection count (`Workspaces (1/5)`) and `Select all` / `Clear` control in its column header — removing redundant nested border layers.
  - **Right column (~58%):** **Include** (`Scripts` with the amber secret-scan warning nested directly beneath it, `Environment variable keys`, `Tasks`), **Local folders & files** (compact 3-way segmented control `Portable stubs` | `Full paths` | `Exclude` with the single active caption beneath it), and **Security** (`Encrypt with password` toggle expanding the password/confirm fields beneath it).
  - In the normal case (5+ workspaces + script warning visible), the dialog fits cleanly without modal-level vertical scrolling.
- **Custom dark-token-styled checkboxes:** replace harsh native white checkboxes (for workspace rows, Include options, and Encrypt with password) with custom styled checkboxes using design-system tokens (keeping native `<input type="checkbox">` with `sr-only` or appearance-none for full keyboard/screen-reader accessibility and passing `src/styles/no-raw-colours.test.ts`).
- **Footer:** show a concise live selection summary on the left (e.g. `1 workspace` / `2 workspaces`, plus suggested filename hint like `qa.orionpack` for single-select or `orion-workspaces.orionpack` for multi-select) with `Cancel` and `Export pack…` on the right.
- **Preserve all existing contracts:** keep all export defaults (`Scripts` ✓, `Env var keys` ✓, `Tasks` ✗, `Portable stubs` selected, encryption off), secret-scan refresh behavior, script warning placement directly beneath `Scripts` (before `Environment variable keys` and `Tasks`), password validation, cancel handling, and IPC payloads (`exportPackToFile`, `scanPackExport`) unchanged.

## Acceptance criteria

- [x] `ShareExportDialog` renders as a wider two-column split layout (`max-w-2xl`) with the expanded Workspaces selector in the left column and Include / Local folders & files / Security options in the right column
- [x] All checkboxes in `ShareExportDialog` use custom design-system token styling (no raw colors; passes `src/styles/no-raw-colours.test.ts`) while preserving accessible checkbox semantics (`getByLabelText` / `toBeChecked`)
- [x] The script secret-scan warning remains nested directly beneath `Scripts` (before `Environment variable keys` and `Tasks`) and disappears when `Scripts` is unchecked
- [x] The footer displays a live selection summary on the left alongside `Cancel` and `Export pack…` on the right
- [x] Regression tests in `src/components/ShareExportDialog.test.tsx` verify the two-column split landmarks/regions and live footer selection summary (failing before the change) while all existing tests for defaults, warning placement, 3-way segmented control, encryption, and cancel/error handling remain green
- [x] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(037)` in the code wherever it lives in code

## Compromises allowed

None planned.

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(037)` comment, where 037 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## User stories addressed

- User stories 32–45: Scannable, zero-scroll desktop Share Workspaces export UX with inline non-blocking script warnings tied directly to Scripts.
