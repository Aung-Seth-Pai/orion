# 019: Rebuild release workflow into gated 4-stage pipeline with single-Draft publishing

- **Parent PRD:** `issues/prd-ci-release-hardening.md`
- **Type:** AFK
- **Blocked by:**
  - `issues/017-release-version-bumper-and-preflight-cli.md`
  - `issues/018-secret-free-test-build-and-macos-verify.md`

## What to build

Rebuild `.github/workflows/release.yml` into the hardened, four-stage gated release pipeline (PRD Module 4 — Release Workflow) that builds on the Module 1 preflight CLI (`issues/017-release-version-bumper-and-preflight-cli.md`) and the no-updater build overlay (`issues/018-secret-free-test-build-and-macos-verify.md`), and extend the static workflow contract test suite to verify every structural and security invariant:

1. **Triggers, dispatch contract & least-privilege permissions:**
   - Trigger on admin-pushed `v*` tags (targeting both platforms) and `workflow_dispatch` requiring an already-existing `v*` tag input and platform choice (`both`, `windows`, `macos`). Remove any text or behavior claiming the workflow creates missing tags.
   - Declare explicit top-level `permissions: { contents: read }` and scope `contents: write` strictly to the release-preparation and release-publishing jobs.
2. **Stage 1 — `preflight` (Linux, read-only, zero secrets):**
   - Resolves the target `v*` tag (from tag push or `workflow_dispatch` input), checks out with full history (`fetch-depth: 0`), confirms the exact `refs/tags/<tag>` exists on the remote, checks out that exact tag commit (never silently building the default branch head), and verifies the tagged commit is an ancestor of `origin/main`.
   - Runs Module 1's preflight CLI against the checked-out tag commit (validating semver syntax, 5-file manifest/lockfile parity, `RELEASE_NOTES.md` line-1 tag match, and prerelease detection).
   - Runs `ralph/expectations.py check` and vendored `ralph/check_map.py`.
   - Outputs normalized tag, bare version, prerelease boolean, and selected platform matrix.
3. **Stage 2 — `verify` (selected platform(s), read-only, zero secrets, no `release` environment):**
   - Checks out the exact tag ref (`refs/tags/<tag>`), restores npm and Rust caches (`Swatinem/rust-cache`), and runs `npm ci`, full production frontend build (`npm run build`), frontend unit tests (`npm test`), Python unit/contract tests, backend tests (`cargo test`), and strict backend clippy (`cargo clippy -- -D warnings`).
   - Ensures failing code never enters the `release` environment, never touches signing credentials, and never creates orphan Draft releases.
4. **Stage 3 — `prepare-release` (Linux, `environment: release`, `contents: write`):**
   - Checks out the exact tag ref to read `RELEASE_NOTES.md`.
   - Queries GitHub for an existing release (draft or published) matching the tag:
     - If none exists: creates a single Draft release (`draft: true`) with the tag, release title (`Orion <tag>`), `RELEASE_NOTES.md` body, and auto-detected `prerelease` flag.
     - If an existing Draft is found: reuses its `release_id` and refreshes its body from `RELEASE_NOTES.md`.
     - If an already-published release is found (staged second-platform addition or retry): reuses its `release_id` without reverting draft status and without overwriting manual release-note edits.
   - Outputs the single `release_id` so parallel Stage 4 runners never race to create duplicate drafts.
5. **Stage 4 — Release build & publish (selected platform(s), `environment: release`, `contents: write`):**
   - Checks out the exact tag ref (`refs/tags/<tag>`), uses `npm ci` (never unpinned `npm install`), and enables npm + Rust build caching (`Swatinem/rust-cache`).
   - Uploads built platform assets to the pre-created `release_id` from Stage 3 (preserving Draft state so existing Windows installs never see `latest.json` until atomic human Publish).
   - Isolates `TAURI_SIGNING_PRIVATE_KEY` exclusively to the Windows release publishing job (either via separate Windows/macOS jobs or strict job-level isolation so the macOS runner never receives or references the signing key at all) and generates/uploads `latest.json` only on Windows.
   - Applies the no-updater build overlay and ad-hoc signing (`APPLE_SIGNING_IDENTITY: '-'`) on the macOS release job so macOS produces only the clean `.dmg` without unusable updater archives.
6. **Workflow contract tests:**
   - Extend the static workflow contract test suite to verify `release.yml`'s 4-stage `needs` graph (`preflight` → `verify` → `prepare-release` → Stage 4), top-level read-only permissions with write scoped only to Stages 3 & 4, `environment: release` scoped only to Stages 3 & 4, zero secret references in Stages 1–2 and macOS Stage 4, `TAURI_SIGNING_PRIVATE_KEY` restricted exclusively to Windows Stage 4, exact tag ref checkouts, `npm ci` (zero `npm install`), Rust cache usage, no-updater override on macOS, prerelease propagation, and no tag-creation claims.

## Acceptance criteria

- [x] `.github/workflows/release.yml` implements the 4-stage pipeline (`preflight` → `verify` → `prepare-release` → platform release publishing) with top-level `contents: read` and `contents: write` + `environment: release` scoped strictly to Stages 3 and 4
- [x] Stage 1 (`preflight`) runs on Linux with zero secrets, verifies remote tag existence and `main`-branch ancestry, runs Module 1 preflight validation, `expectations.py check`, and vendored `check_map.py`, and emits normalized tag, version, prerelease flag, and platform matrix
- [x] Stage 2 (`verify`) checks out the exact tag ref with zero secrets and runs `npm ci`, `npm run build`, `npm test`, Python unit/contract tests, `cargo test`, and strict `cargo clippy -- -D warnings` on every selected platform
- [x] Stage 3 (`prepare-release`) idempotently creates a single Draft release (with auto-detected `prerelease`), refreshes body if an existing Draft is reused, or reuses an already-published release ID without reverting draft state or overwriting release notes
- [x] Stage 4 checks out the exact tag ref, uses `npm ci` and Rust caching, isolates `TAURI_SIGNING_PRIVATE_KEY` and updater JSON generation exclusively to the Windows release job, and builds macOS with ad-hoc signing (`-`) and the no-updater overlay (zero signing key access, zero updater archives)
- [x] Manual `workflow_dispatch` requires an existing `v*` tag (no tag-creation behavior or description) and supports `both`, `windows`, and `macos`
- [x] Tests cover the new behavior through the module's interface (static workflow contract tests pinning all `release.yml` security, gating, caching, checkout, and isolation invariants) and pass in `ralph/check.sh`
- [x] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(019)` in the code wherever it lives in code

## Compromises allowed

- [skipped] Stage 4 release jobs do not yet run post-build Windows/macOS bundle verification or upload per-platform SHA-256 checksum files → resolved in `issues/020-post-build-release-verification-and-checksums.md`
- [skipped] GitHub Actions referenced in `.github/workflows/release.yml` remain on mutable version tags (`@v4`, `@v2`, `@v0`, `@stable`) instead of verified 40-character commit SHAs → resolved in `issues/022-pin-action-shas-and-configure-dependabot.md`
- [decision] `tauri-apps/tauri-action` parameters for uploading to a pre-created Draft `releaseId` with `includeUpdaterJson: true` are configured provisionally without live upstream source verification → resolved in `issues/022-pin-action-shas-and-configure-dependabot.md`

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(019)` comment, where 019 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## Compromises to resolve

- [x] [skipped] Remote git tag existence and `main`-branch commit-ancestry verification not yet wired into `.github/workflows/release.yml` → wired into Stage 1 `preflight` (from `issues/017-release-version-bumper-and-preflight-cli.md`)

Before starting, check `issues/compromises.md` for open entries owned by this issue, including any added while earlier issues were implemented, and search the code for their `COMPROMISE(` markers. This issue isn't done until each one is resolved: replaced with the intended design, or kept by an explicit user decision. Then its markers are removed and its register entry is updated.

## User stories addressed

- User story 9: As a maintainer protecting the Windows auto-updater signing key, I want the signing key passed only to the Windows release-publishing job inside the protected `release` environment — never to CI, never to test builds, and never to macOS release runners — so that the blast radius of the private key is minimized without rotating the key or breaking existing Windows installs.
- User story 11: As a macOS user downloading a Track A release, I want the GitHub Release to contain only the clean ad-hoc signed disk image (and checksum file) without unusable updater archives or signatures, so that the release assets match how macOS installation and manual updates actually work. *(No-updater build configured here; post-build verification and checksum upload completed in `issues/020-post-build-release-verification-and-checksums.md`.)*
- User story 13: As a maintainer pushing an admin-created `v*` tag, I want a fast preflight job to fail before booting Windows or macOS runners if the tag is malformed or missing, if the tagged commit is not on the main branch, if any manifest or Rust lockfile version disagrees with the tag, if the release notes are missing or do not name the exact version tag on line one, or if repository integrity checks fail, so that broken or stale releases are caught in seconds.
- User story 14: As a maintainer shipping a release, I want tests, strict clippy linting, and the production frontend build to pass on every targeted platform in a secret-free verification stage before the release environment is entered or any draft release is created, so that failing code never touches signing credentials or creates orphan drafts.
- User story 15: As a maintainer cutting a dual-platform release, I want the workflow to pre-create a single Draft GitHub Release before parallel Windows and macOS builds fan out, so that parallel runners never race to create duplicate draft releases and existing Windows users never receive an updater manifest until I click Publish atomically.
- User story 16: As a maintainer cutting a prerelease such as a release candidate or beta tag, I want the workflow to automatically mark the GitHub Release as a prerelease when the version tag contains a prerelease hyphen suffix, so that stable Windows installs querying the latest stable updater endpoint never auto-update to prereleases.
- User story 17: As a maintainer doing a staged release (for example shipping Windows first and adding macOS later) or retrying a single failed platform, I want manual release dispatch to require an already-existing `v*` tag, check out that exact tag's commit rather than the default branch head, run verification and build only for the selected platform(s), and reuse an existing Draft or already-published release without reverting a published release to draft or overwriting manual release-note edits.
- User story 18: As a maintainer relying on repeatable builds, I want release builds to use clean lockfile installs and Rust build caching, so that release dependencies match tested lockfiles and release build times stay fast.
