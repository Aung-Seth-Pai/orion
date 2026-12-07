# 006: Mask environment variable values in EnvVarsModal

- **Parent PRD:** `issues/prd.md`
- **Type:** AFK
- **Blocked by:** None, can start immediately

## What to build

Implement `E10` in the Environment Variables modal so stored workspace secrets (API keys, tokens, database URIs) are masked by default (`••••••••`) instead of displayed in plain text when the modal opens. Provide a per-row Show/Hide eye toggle (consistent with the existing password-reveal pattern in `ExportPasswordDialog`) so the user can inspect one value at a time without exposing every other secret on screen. Keep SQLite storage plaintext as agreed.

See `issues/prd.md` (Phase 2 — Security and Privacy Fixes) and `docs/expectations.md` (`E10`).

## Acceptance criteria

- [x] Stored non-empty environment variable values render masked by default (e.g., `••••••••`) when `EnvVarsModal` opens; empty values remain clearly indicated (e.g., `«empty»`)
- [x] Each stored variable row has an accessible Show/Hide eye toggle button (`aria-label`) that reveals or hides only that row's value independently
- [x] Adding, updating, and deleting variables continues to work identically (including alphabetical sorting, Enter to save, Escape to close, and optimistic delete rollback on error)
- [x] `src/components/__tests__/EnvVarsModal.test.tsx` pins `E10` through the component's rendered DOM and mocked IPC interface (masking by default, per-row reveal/hide, CRUD flows)
- [x] `npm test` and `npm run build` pass cleanly
- [x] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(006)` in the code wherever it lives in code

## Compromises allowed

None planned.

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(006)` comment, where 006 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## User stories addressed

- User story 10: As a user managing workspace API keys and secrets, I want environment variable values in the Environment Variables modal to be masked by default with a per-row Show/Hide toggle, so that secrets are not exposed casually on screen while keeping local SQLite storage simple (`E10`).
