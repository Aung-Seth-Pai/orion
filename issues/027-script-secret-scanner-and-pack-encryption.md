# 027: Script secret scanner and optional pack encryption

- **Parent PRD:** `issues/prd.md`
- **Type:** AFK
- **Blocked by:** `issues/026-share-workspaces-ux-and-plaintext-pack-export.md`

## What to build

Complete the Share Export workflow by adding pre-export script secret scanning and optional password encryption for `.orionpack` files.

- **Script Secret Scanner (new, deep, pure):** Given selected scripts, the current user's home directory and username, and current env var values for the selected workspaces, return per-script non-blocking warnings identifying which category matched (`homePath`, `username`, `envValue`) and the env key name when an env value matched. Ignore empty or short env values (under 4 characters), match paths/usernames case-insensitively and env values exactly, never echo any secret value in the output, and never modify scripts.
- **IPC command `scan_pack_export`:** Takes selected workspace IDs and `includeScripts`, runs the scanner against the database, and returns warnings for inline display. Update `commands_contract.rs`.
- **Optional encryption:** Extend Pack Codec and `export_pack_to_file` to accept an optional password, sealing the pack with the existing AES-256-GCM/Argon2id envelope (`crypto.rs`) only after the user confirms the save dialog (no key derivation on cancel, destination file untouched on bad password or error).
- **Frontend:** Add inline non-blocking secret-scan warnings in the Share Export dialog (refreshed whenever workspace selection or the Scripts toggle changes) and an "Encrypt with password" toggle reusing the existing `ExportPasswordDialog` pattern.

See `issues/prd.md` sections **User Stories (43–45)**, **Implementation Decisions (Script Secret Scanner, Pack Codec, New IPC commands, Frontend)**, and **Testing Decisions**.

## Acceptance criteria

- [ ] Script Secret Scanner unit tests cover home path, username, and env value matches, the <4-char ignore threshold, case sensitivity rules, no echoed secrets, and unmodified script content
- [ ] `scan_pack_export` IPC command is registered with camelCase JSON and pinned in `commands_contract.rs`
- [ ] Pack Codec and `export_pack_to_file` support optional password encryption using the existing AES-256-GCM/Argon2id envelope, with contract tests covering encrypted round-trip, wrong-password rejection, and untouched destination on error
- [ ] Share Export dialog displays inline non-blocking warnings refreshed on selection/scripts changes, and offers an "Encrypt with password" option reusing the password dialog pattern
- [ ] Scripts are exported verbatim even when they trigger secret-scan warnings
- [ ] Frontend Vitest/RTL tests cover warning display/refresh and the encryption toggle flow
- [ ] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(027)` in the code wherever it lives in code

## Compromises allowed

None planned.

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(027)` comment, where 027 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## Compromises to resolve

- [ ] [skipped] Optional password encryption in Share Export dialog and `export_pack_to_file` → full encrypted pack export (from `issues/026-share-workspaces-ux-and-plaintext-pack-export.md`)
- [ ] [skipped] Inline script secret-scan warnings before export → pre-export secret scanning in Share Export dialog (from `issues/026-share-workspaces-ux-and-plaintext-pack-export.md`)

Before starting, check `issues/compromises.md` for open entries owned by this issue, including any added while earlier issues were implemented, and search the code for their `COMPROMISE(` markers. This issue isn't done until each one is resolved: replaced with the intended design, or kept by an explicit user decision. Then its markers are removed and its register entry is updated.

## User stories addressed

- User story 43: As an Orion user, I want a non-blocking warning listing scripts that contain my home path, username or a current env var value, so that I can catch hard-coded secrets before sharing.
- User story 44: As an Orion user, I want scripts exported exactly as written even when they trigger a warning, so that Orion never rewrites my code.
- User story 45: As an Orion user, I want an optional "Encrypt with password" checkbox, so that I can share sensitive packs over untrusted channels.
