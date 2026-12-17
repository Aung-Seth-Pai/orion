# 036: One-click row editing and masked value input in EnvVarsModal

- **Parent PRD:** `issues/prd.md`
- **Type:** AFK
- **Blocked by:** None, can start immediately

## What to build

In `src/components/EnvVarsModal.tsx`, real-desktop QA surfaced two usability and privacy issues when filling in `Empty` environment variables imported from a shared pack (or updating existing secrets):

1. **No one-click edit from existing rows:** Clicking an existing variable row (e.g. `API_TOKEN = «empty» [Empty]`) does nothing, forcing users to manually retype `API_TOKEN` in the `NAME` input or delete and recreate the variable.
2. **Unmasked value input:** The `value` input field in the add/update bar renders as plain text (`type="text"`), exposing secrets on screen while typing.

Update `EnvVarsModal.tsx` so that:
- Clicking an existing variable row (or an accessible edit button on the row, without interfering with the row's Show/Hide eye toggle or Delete button) populates the `NAME` input with `v.envKey`, clears or pre-fills appropriately (leaving `value` empty for `Empty` rows — or ready to overwrite — so secrets are never leaked into an unmasked field), and **focuses the `value` input** so the user can type the new value and press Enter immediately.
- The `value` input field is **masked (`type="password"`) by default**, with an accessible **Show/Hide eye toggle button** (`aria-label`, `aria-pressed`) right beside/inside the input to reveal or hide characters while typing. Submitting resets the input reveal state back to masked.
- All existing behavior pinned by `E10` (stored non-empty values masked by default with per-row Show/Hide eye toggle, `Empty` badge on empty values, alphabetical ordering, optimistic delete rollback, Escape to close) remains intact.

## Acceptance criteria

- [x] Clicking an existing variable row (e.g. an `Empty` variable) populates the `NAME` field with its key and focuses the `value` input, allowing immediate update on Enter or `+ Set`
- [x] Clicking the row's Show/Hide eye toggle or Delete button does not trigger row-selection edit
- [x] The `value` input field has `type="password"` by default and includes an accessible Show/Hide eye toggle that switches between `type="password"` and `type="text"`, resetting to masked after saving
- [x] Regression tests in `src/components/__tests__/EnvVarsModal.test.tsx` verify one-click row selection + focus on `value` + update, and verify the `value` input is masked by default and toggles visibility via its eye button (failing before the fix)
- [x] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(036)` in the code wherever it lives in code

## Compromises allowed

None planned.

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(036)` comment, where 036 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## User stories addressed

- User story 75: As a recipient, I want env vars with empty values marked "Empty" in the variables editor, so that I know which ones to fill in.
- Expectation E10: Environment variable values in `EnvVarsModal` are masked by default with a per-row Show/Hide eye toggle.
