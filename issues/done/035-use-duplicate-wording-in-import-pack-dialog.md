# 035: Use friendlier Duplicate wording instead of Conflict in Import Pack dialog

- **Parent PRD:** `issues/prd.md`
- **Type:** AFK
- **Blocked by:** None, can start immediately

## What to build

In `src/components/ImportPackDialog.tsx`, when an imported `.orionpack` contains a workspace whose name already exists locally, the UI labels it `"Conflict"` and offers `"Apply to all conflicts"`. Real-desktop QA found `"Conflict"` unnecessarily alarming for a safe, additive merge/copy workflow.

Replace user-facing `"Conflict"` / `"conflicts"` copy in `ImportPackDialog.tsx` with friendlier **"Duplicate"** / **"duplicates"** wording (e.g., `"Duplicate"` badge on matching workspaces, `"Apply to all duplicates"` bulk selector, and matching helper text). Keep all backend IPC types/field names (`conflicts`, `conflictAction`, etc.) and merge/copy/skip behavior completely unchanged so no IPC contract is broken.

## Acceptance criteria

- [x] `ImportPackDialog.tsx` displays `"Duplicate"` (instead of `"Conflict"`) on workspaces whose name already exists, and labels the bulk action `"Apply to all duplicates"` (instead of `"Apply to all conflicts"`)
- [x] Backend IPC payloads (`conflictAction`, `ImportPackOptions`, `PackPreview`) remain unchanged
- [x] Regression tests in `src/components/ImportPackDialog.test.tsx` assert the `"Duplicate"` badge and `"Apply to all duplicates"` control (failing before the fix) and confirm merge/copy/skip submission works unchanged
- [x] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(035)` in the code wherever it lives in code

## Compromises allowed

None planned.

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(035)` comment, where 035 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## User stories addressed

- User stories 53–56: Clear, friendly duplicate-workspace handling during additive pack import.
