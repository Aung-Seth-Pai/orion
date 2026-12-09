# 022: Pin all GitHub Actions to verified 40-char commit SHAs and configure Dependabot

- **Parent PRD:** `issues/prd-ci-release-hardening.md`
- **Type:** HITL
- **Blocked by:** `issues/020-post-build-release-verification-and-checksums.md`

## What to build

Harden Orion's GitHub Actions supply chain (PRD Module 4 — Action Pinning & Dependabot) by resolving every external action across `.github/workflows/ci.yml`, `.github/workflows/test-build.yml`, and `.github/workflows/release.yml` to a verified 40-character commit SHA from upstream, verifying upstream `tauri-apps/tauri-action` Draft-upload behavior, configuring weekly Dependabot updates, and tightening the workflow contract tests to enforce immutable SHA pinning permanently:

1. **Resolve and pin every external action reference:**
   - Query upstream GitHub repositories (e.g. via `git ls-remote` or `gh api`) for every action used across all three workflows (`actions/checkout`, `actions/setup-node`, `dtolnay/rust-toolchain`, `Swatinem/rust-cache`, `tauri-apps/tauri-action`, `actions/upload-artifact`, and any helper action such as `actions/github-script` if used).
   - Replace every mutable tag/branch reference with its exact verified 40-character hexadecimal commit SHA plus a trailing human-readable version comment (e.g. `@<40-hex-sha> # v4.x.y`).
2. **Verify upstream `tauri-apps/tauri-action` Draft `releaseId` + `includeUpdaterJson` support:**
   - Inspect the exact upstream commit/release of `tauri-apps/tauri-action` being pinned to confirm its exact input names and behavior when uploading Windows assets + `latest.json` (`includeUpdaterJson: true`) and macOS `.dmg` assets to a pre-created Draft `releaseId` (without publishing the draft prematurely or creating duplicate releases).
   - Adjust `.github/workflows/release.yml` Stage 3 / Stage 4 if upstream `tauri-action` requires specific parameter names or flags.
3. **Configure Dependabot for GitHub Actions:**
   - Add `.github/dependabot.yml` monitoring the `github-actions` package ecosystem on a `weekly` schedule so pinned action SHAs stay current via reviewable pull requests.
4. **Tighten workflow & supply-chain contract tests:**
   - Update the static workflow contract test suite (seeded in `issues/016-vendor-integrity-checkers-and-harden-ci.md`) to assert that every `uses:` reference across all workflows is pinned to a full 40-character hexadecimal commit SHA with a version comment (removing any temporary allowance from `016`/`018`/`019`) and that `.github/dependabot.yml` configures weekly `github-actions` updates.

## Acceptance criteria

- [x] Every external `uses:` reference in `.github/workflows/ci.yml`, `.github/workflows/test-build.yml`, and `.github/workflows/release.yml` is pinned to a verified 40-character hexadecimal commit SHA resolved directly from upstream, with a trailing human-readable version comment
- [x] Upstream `tauri-apps/tauri-action` behavior at the pinned SHA is verified for uploading to a pre-created Draft `releaseId` with `includeUpdaterJson: true` on Windows and without updater JSON on macOS, and `.github/workflows/release.yml` matches the verified inputs
- [x] `.github/dependabot.yml` is added and configured for weekly `github-actions` ecosystem updates
- [x] Tests cover the new behavior through the module's interface (static contract tests enforce 40-char hex SHA pinning + version comments across all three workflows and validate `.github/dependabot.yml`) and pass in `ralph/check.sh`
- [x] All four resolved compromises from `016`, `018`, and `019` have their `COMPROMISE(` code markers removed and their status updated to `resolved` in `issues/compromises.md`
- [x] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(022)` in the code wherever it lives in code *(none introduced)*

## Human input needed

- **Network access & upstream verification:** Resolving live 40-character commit SHAs from upstream GitHub repositories and inspecting `tauri-apps/tauri-action`'s exact source/docs for `releaseId` + `includeUpdaterJson: true` on Draft releases requires network access (not available in default sandboxed AFK runs).
- **Expected provider:** Maintainer running this issue interactively (e.g. via `bash ralph/once.sh` or directly in chat) to allow upstream git/GitHub lookups and approve any `tauri-action` input adjustment if upstream behavior differs from the provisional Stage 3/4 wiring.

## Compromises allowed

None planned.

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(022)` comment, where 022 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## Compromises to resolve

- [x] [skipped] Mutable GitHub Action version tags in `.github/workflows/ci.yml` → verified 40-char commit SHAs with version comments (from `issues/016-vendor-integrity-checkers-and-harden-ci.md`)
- [x] [skipped] Mutable GitHub Action version tags in `.github/workflows/test-build.yml` → verified 40-char commit SHAs with version comments (from `issues/018-secret-free-test-build-and-macos-verify.md`)
- [x] [skipped] Mutable GitHub Action version tags in `.github/workflows/release.yml` → verified 40-char commit SHAs with version comments (from `issues/019-gated-four-stage-release-pipeline.md`)
- [x] [decision] Provisional `tauri-action` Draft `releaseId` + `includeUpdaterJson: true` inputs → verified against pinned upstream `tauri-apps/tauri-action` commit (from `issues/019-gated-four-stage-release-pipeline.md`)

Before starting, check `issues/compromises.md` for open entries owned by this issue, including any added while earlier issues were implemented, and search the code for their `COMPROMISE(` markers. This issue isn't done until each one is resolved: replaced with the intended design, or kept by an explicit user decision. Then its markers are removed and its register entry is updated.

## User stories addressed

- User story 7: As a maintainer hardening the software supply chain, I want every GitHub Action across all workflows pinned to a full 40-character commit SHA with a human-readable version comment, so that upstream tag hijacking cannot inject untrusted code into CI or signed releases.
- User story 8: As a maintainer keeping pinned actions current without manual drudgery, I want automated dependency update checks configured for GitHub Actions, so that SHA updates arrive as reviewable pull requests.
