# 021: Author the operational release runbook

- **Parent PRD:** `issues/prd-ci-release-hardening.md`
- **Type:** AFK
- **Blocked by:** `issues/020-post-build-release-verification-and-checksums.md`

## What to build

Author Orion's dedicated operational release runbook (PRD Module 5 — Release Runbook Documentation, e.g. `docs/RELEASE_RUNBOOK.md`) synchronized with the exact CLI commands, workflow names, inputs, and artifact filenames established in `issues/016`–`issues/020`:

1. **One-time optional GitHub UI secret hardening:** exact step-by-step instructions for migrating `TAURI_SIGNING_PRIVATE_KEY` from Repository secrets to `release` Environment secrets in GitHub Settings using the exact same private key value (zero key rotation, zero impact on existing Windows auto-updater installs).
2. **Standard dual-platform release checklist:** running the Module 1 local version-bump command, updating `RELEASE_NOTES.md` (with the exact `v*` tag on line 1), verifying locally with the preflight CLI and `ralph/check.sh`, opening a PR and merging with green Windows + macOS CI on `main`, pushing the admin-created `v*` tag (noting the tag ruleset restriction), monitoring the 4-stage pipeline (`preflight` → `verify` → `prepare-release` → Stage 4 builds), inspecting the resulting Draft release (installers, `SHA256SUMS-windows.txt`, `SHA256SUMS-macos.txt`, `latest.json`, and absence of macOS updater archives), and clicking **Publish** atomically.
3. **Prerelease flow:** cutting `vX.Y.Z-rc.N` / `-beta.N` tags, how prerelease auto-detection marks the GitHub Release as a prerelease, and why stable Windows installs querying `/releases/latest/download/latest.json` never auto-update to prereleases.
4. **Staged single-platform publishing & failure recovery:** using manual `workflow_dispatch` on an already-existing `v*` tag with platform selection (`windows`, `macos`, `both`), reusing an existing Draft or already-published release without reverting draft state or overwriting manual release-note edits, deleting an unpublished Draft + re-tagging when something fails pre-publish, and cutting a patch release instead of mutating tags once published.
5. **Track A macOS verification steps:** documenting what CI checks (`codesign --verify --deep --strict`, non-empty `.dmg`, no updater archives) and what a human verifies on Apple Silicon hardware (`Test build` artifact or Draft `.dmg` install/launch steps).
6. **Verify runbook accuracy automatically:** add a lightweight test in the Python test suite confirming the runbook exists and references the real CLI script paths, workflow paths, and checksum filenames so documentation cannot silently drift from the tooling.

## Acceptance criteria

- [x] Dedicated release runbook exists in `docs/` (e.g. `docs/RELEASE_RUNBOOK.md`) covering all five required operational areas: optional `release`-environment secret migration, standard dual-platform release flow (through atomic Draft Publish), prerelease flow, staged single-platform dispatch and failure recovery, and Track A macOS verification
- [x] Every CLI command, workflow filename, dispatch input (`tag`, `platforms`), and artifact/checksum filename (`SHA256SUMS-windows.txt`, `SHA256SUMS-macos.txt`, `latest.json`) in the runbook matches the actual repository implementation verbatim
- [x] Tests cover the new behavior through the module's interface (automated check verifying the runbook exists and its referenced script/workflow paths and key operational sections stay valid) and pass in `ralph/check.sh`
- [x] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(021)` in the code wherever it lives in code

## Compromises allowed

None planned.

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(021)` comment, where 021 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## User stories addressed

- User story 22: As a maintainer cutting releases infrequently, I want a concise, exact release runbook documenting standard releases, prereleases, staged platform publishing, failure recovery, draft inspection, atomic publishing, and the optional one-time step to move the signing secret into the `release` environment, so that every release follows the same reliable checklist.
