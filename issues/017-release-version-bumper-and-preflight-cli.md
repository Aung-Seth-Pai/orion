# 017: Build release version bumper, sync drifted lockfile, and add preflight CLI

- **Parent PRD:** `issues/prd-ci-release-hardening.md`
- **Type:** AFK
- **Blocked by:** `issues/016-vendor-integrity-checkers-and-harden-ci.md`

## What to build

Build Module 1 (Release Version & Preflight Tooling) as a zero-dependency, cross-platform Python CLI using only the Python standard library (following `ralph/expectations.py`'s Windows UTF-8/LF console handling) and bring the repository's drifted lockfile back into sync:

1. **Version bump command** (PRD Module 1 — Interface: Version Bump):
   - Accepts a bare semantic version (`X.Y.Z` or `X.Y.Z-prerelease`) and rejects leading `v` or malformed semver with clear diagnostics and a non-zero exit code.
   - Surgically updates the version field in all five version-bearing files: `package.json`, `package-lock.json` (both top-level `version` and root `packages[""].version`), `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock` (the `orion` root package entry only), and `src-tauri/tauri.conf.json`, preserving unrelated keys, existing indentation/formatting, and line endings.
   - Run the bumper against the repository to sync the currently drifted `package-lock.json` (`0.2.1` → `0.5.0`) so all five manifests match `0.5.0`.
2. **Preflight check command** (PRD Module 1 — Interface: Preflight Check):
   - Accepts a `v*` release tag, validates strict semantic version tag syntax (`vX.Y.Z` or `vX.Y.Z-prerelease`), extracts the bare version, and detects whether the tag is a prerelease (presence of a hyphen suffix after `X.Y.Z`).
   - Verifies exact version equality across `package.json`, `package-lock.json` (root + `packages[""]`), `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock` (`orion` package entry), `src-tauri/tauri.conf.json`, and the tag.
   - Verifies `RELEASE_NOTES.md` exists, is non-empty, and contains the exact `v*` tag on its first non-empty line.
   - Emits clear diagnostic errors naming the mismatched file(s) or release-notes problem and outputs machine-readable/structured metadata (normalized tag, bare version, prerelease flag) for callers such as `release.yml`.
3. **System-map coverage & test integration** (PRD Module 3 & Testing Decisions):
   - Register the new release-tooling Python script location cleanly with the vendored system-map coverage rules (`ralph/check_map.py` / `ralph/qa_context.py` or `docs/system-map.md`) so `ralph/check_map.py` runs with no unexpected unmapped-file warnings.
   - Add Python `unittest` tests (picked up automatically by `ralph/check.sh` and `ci.yml` from `issues/016-vendor-integrity-checkers-and-harden-ci.md`) exercising both CLI interfaces on isolated temporary fixtures.

## Acceptance criteria

- [ ] The version-bump CLI accepts valid `X.Y.Z` and `X.Y.Z-prerelease` inputs, rejects leading `v` and invalid semver with non-zero exit, and surgically updates all five version-bearing files while preserving unrelated keys, formatting, and line endings
- [ ] `package-lock.json` in the repository is synced to `0.5.0` (both top-level `version` and `packages[""].version`), and running the preflight CLI against the live repo with `v0.5.0` exits 0
- [ ] The preflight CLI validates strict `v*` semver tag syntax, detects prerelease suffixes (`-rc.1`, `-beta.2`, etc.), fails with clear per-file diagnostics if any single manifest or lockfile disagrees with the tag, and fails if `RELEASE_NOTES.md` is missing, empty, or does not contain the exact `v*` tag on its first non-empty line
- [ ] `ralph/check_map.py` runs cleanly with no unexpected unmapped-file warnings for the new tooling scripts
- [ ] Tests cover the new behavior through the module's interface (isolated fixture tests for valid/invalid semver & tags, prerelease detection, surgical bump formatting/line-ending preservation, drift detection per file, and release notes validation) and pass in `ralph/check.sh`
- [ ] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(017)` in the code wherever it lives in code

## Compromises allowed

- [skipped] Remote git tag existence and `main`-branch commit-ancestry verification are not yet wired into `.github/workflows/release.yml`'s preflight job → resolved in `issues/019-gated-four-stage-release-pipeline.md`

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(017)` comment, where 017 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## User stories addressed

- User story 12: As a maintainer preparing a release locally, I want a single version-bump command that validates semantic versioning and updates all version-bearing frontend, Rust, lockfile, and desktop app manifests consistently, so that manifest versions never drift apart.
- User story 13: As a maintainer pushing an admin-created `v*` tag, I want a fast preflight job to fail before booting Windows or macOS runners if the tag is malformed or missing, if the tagged commit is not on the main branch, if any manifest or Rust lockfile version disagrees with the tag, if the release notes are missing or do not name the exact version tag on line one, or if repository integrity checks fail, so that broken or stale releases are caught in seconds. *(Local CLI manifest, tag, and release-notes validation; workflow preflight wiring completed in `issues/019-gated-four-stage-release-pipeline.md`.)*
- User story 16: As a maintainer cutting a prerelease such as a release candidate or beta tag, I want the workflow to automatically mark the GitHub Release as a prerelease when the version tag contains a prerelease hyphen suffix, so that stable Windows installs querying the latest stable updater endpoint never auto-update to prereleases. *(Prerelease detection in preflight CLI; Draft creation flag wired in `issues/019-gated-four-stage-release-pipeline.md`.)*
