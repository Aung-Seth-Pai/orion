# 018: Make test-build secret-free with no-updater override and macOS signature verification

- **Parent PRD:** `issues/prd-ci-release-hardening.md`
- **Type:** AFK
- **Blocked by:** `issues/016-vendor-integrity-checkers-and-harden-ci.md`

## What to build

Build the no-updater Tauri config overlay, the macOS bundle verification interface of Module 2, and harden `.github/workflows/test-build.yml` end to end so ad-hoc hardware test builds run from any branch with zero secrets and strict macOS ad-hoc signature verification:

1. **No-updater desktop build overlay** (PRD Module 4 — No-Updater Build Override):
   - Add a minimal Tauri configuration overlay (e.g. `src-tauri/tauri.conf.no-updater.json`) that sets `bundle.createUpdaterArtifacts` to `false`.
   - Leave `src-tauri/tauri.conf.json` completely untouched so existing Windows auto-updater compatibility (public key, update endpoint URL, and `createUpdaterArtifacts: true`) stays intact.
2. **macOS bundle verification CLI** (PRD Module 2 — Interface: macOS Verification):
   - Start Module 2 as a zero-dependency cross-platform Python CLI implementing the macOS verification interface: given a release bundle output directory and an injectable signature-checker command (defaulting to strict deep `codesign` verification), confirm the `.dmg` exists and is non-empty, confirm no unexpected macOS updater tarball (`.tar.gz`) or signature (`.sig`) artifacts were generated, and verify the built `.app` bundle passes strict deep signature verification.
   - Register the new script cleanly with the system-map coverage rules so `ralph/check_map.py` stays warning-free.
3. **Harden `.github/workflows/test-build.yml`** (PRD Module 4 — Test-Build Workflow):
   - Declare explicit top-level `permissions: { contents: read }`.
   - Remove `TAURI_SIGNING_PRIVATE_KEY` and all secret references completely (no `release` environment required).
   - Pass the no-updater configuration overlay via Tauri CLI config flag on all platforms (`macos`, `windows`, `both`), keeping ad-hoc signing (`APPLE_SIGNING_IDENTITY: '-'`) on `macos-15`.
   - Keep build-only speed (no test/clippy re-run) while running the Module 2 macOS bundle + strict deep signature verification step before uploading installer artifacts with 14-day retention.
4. **Unit & static workflow contract tests** (PRD Testing Decisions):
   - Add Python `unittest` tests for the macOS verifier (happy path with mocked signature verifier, non-zero signature verifier exit code, missing/empty `.dmg`, failure when unexpected updater archive or signature is present).
   - Extend the static workflow contract test suite (seeded in `issues/016-vendor-integrity-checkers-and-harden-ci.md`) to assert: `test-build.yml` declares top-level `contents: read`, references zero secrets, uses the no-updater config overlay, runs macOS verification, and `src-tauri/tauri.conf.json` still preserves the exact updater public key, endpoint URL, and `createUpdaterArtifacts: true`.

## Acceptance criteria

- [ ] A minimal no-updater Tauri config overlay disables `bundle.createUpdaterArtifacts`, while `src-tauri/tauri.conf.json` remains unchanged (updater public key, endpoint URL, and `createUpdaterArtifacts: true` preserved)
- [ ] Module 2's macOS verification CLI confirms a non-empty `.dmg`, rejects unexpected macOS updater `.tar.gz`/`.sig` artifacts, and runs strict deep signature verification against the `.app` bundle via an injectable command
- [ ] `.github/workflows/test-build.yml` declares explicit top-level `contents: read` permissions, references zero secrets, uses no protected environment, applies the no-updater overlay on all platforms, keeps `APPLE_SIGNING_IDENTITY: '-'` on macOS, runs the macOS bundle/signature check before artifact upload, and retains artifacts for 14 days
- [ ] `ralph/check_map.py` runs cleanly with no unexpected unmapped-file warnings for the new tooling script
- [ ] Tests cover the new behavior through the module's interface (macOS verifier unit tests on temp fixtures plus static workflow/config contract tests for `test-build.yml`, the no-updater overlay, and `tauri.conf.json`) and pass in `ralph/check.sh`
- [ ] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(018)` in the code wherever it lives in code

## Compromises allowed

- [skipped] GitHub Actions referenced in `.github/workflows/test-build.yml` remain on mutable version tags (`@v4`, `@v2`, `@v0`, `@stable`) instead of verified 40-character commit SHAs → resolved in `issues/022-pin-action-shas-and-configure-dependabot.md`
- [skipped] No-updater bundle output and macOS strict deep `codesign` verification are validated via local unit tests and static workflow contract tests rather than live GitHub Windows and `macos-15` runners → resolved in `issues/023-live-github-actions-verification-and-secret-scope.md`

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(018)` comment, where 018 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## User stories addressed

- User story 6: As a maintainer of a public repository, I want CI and test-build workflows to declare explicit read-only token permissions, never use privileged pull-request triggers, and never reference secrets, so that external fork contributions remain strictly isolated even after approval. *(Completes test-build half; CI half in `issues/016-vendor-integrity-checkers-and-harden-ci.md`.)*
- User story 10: As a developer testing an in-progress feature branch on a Mac or Windows machine, I want to trigger the manual test-build workflow from any branch without requiring release environment approval or any signing secrets, so that real-hardware testing stays fast and frictionless.
- User story 19: As a maintainer publishing unsigned indie installers on macOS, I want both release builds and test builds to verify the built application's ad-hoc signature with strict deep signature verification and confirm the disk image exists and is non-empty, so that a silently unsigned Apple Silicon binary that crashes on launch can never be published. *(Test-build half; release-workflow half completed in `issues/020-post-build-release-verification-and-checksums.md`.)*
