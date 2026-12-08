# 016: Vendor repo integrity checkers and harden CI workflow

- **Parent PRD:** `issues/prd-ci-release-hardening.md`
- **Type:** AFK
- **Blocked by:** None, can start immediately

## What to build

Establish the tracer bullet for Orion's hardened CI and repository-integrity pipeline end to end:

1. **Vendor the repository integrity checkers** (PRD Module 3): copy `check_map.py` and `qa_context.py` from the QA skill into `ralph/` alongside the existing `ralph/expectations.py` so CI and local checks have zero external skill-folder dependency. Keep the exact exit semantics (non-zero on missing map commit ancestry, missing tracked files, missing test files/symbols, uncited contract claims, or invalid expectation pins; exit 0 with warnings on stale module cards or unmapped source files).
2. **Harden `.github/workflows/ci.yml`** (PRD Module 4 — CI Workflow):
   - Trigger only on `pull_request` targeting `main`, `push` to `main`, and `workflow_dispatch` (removing the duplicate `push: branches: ['**']` trigger).
   - Scope the concurrency group by workflow and ref, canceling in-progress runs only for pull requests and never for pushes to `main`.
   - Declare explicit top-level read-only `contents: read` permissions, use zero secrets, and never use privileged PR triggers (`pull_request_target`).
   - Preserve the exact matrix job display names `x86_64-pc-windows-msvc` (Windows) and `aarch64-apple-darwin` (Apple Silicon macOS) so active branch protection rulesets keep working untouched.
   - Check out with full git history (`fetch-depth: 0`) so `check_map.py` commit-ancestry checks succeed.
   - Run `expectations.py check` and the vendored `check_map.py` immediately after checkout for fast failure, then run clean dependency install (`npm ci`), full production frontend build (`npm run build`), frontend unit tests (`npm test`), Python tooling/contract unit tests, backend tests, and strict backend clippy across all targets.
3. **Seed the workflow & tooling contract test suite and wire local feedback loops** (PRD Testing Decisions):
   - Create a zero-dependency cross-platform Python `unittest` suite (following `ralph/expectations.py`'s UTF-8/LF style and `src-tauri/tests/security_config.rs`'s static config-assertion pattern) that parses `.github/workflows/ci.yml` and verifies all CI invariants above, plus tests the vendored `check_map.py` behavior.
   - Wire `ralph/expectations.py check`, vendored `ralph/check_map.py`, and the Python `unittest` suite into both `ralph/check.sh` and `.github/workflows/ci.yml` so subsequent slices automatically run their new Python unit and workflow contract tests locally and in CI.

## Acceptance criteria

- [x] `ralph/check_map.py` and `ralph/qa_context.py` are vendored into `ralph/` with no external skill-folder dependency and pass against the current repository (`docs/system-map.md`)
- [x] `.github/workflows/ci.yml` triggers only on PRs targeting `main`, pushes to `main`, and `workflow_dispatch`; cancels stale runs only on PRs (never on `main`); declares top-level `permissions: { contents: read }` with zero secrets; preserves exact job names `x86_64-pc-windows-msvc` and `aarch64-apple-darwin`; checks out with `fetch-depth: 0`; runs `expectations.py check` and `check_map.py` early; and runs `npm run build`, `npm test`, Python unit/contract tests, `cargo test`, and strict `cargo clippy -- -D warnings`
- [x] `ralph/check.sh` runs `ralph/expectations.py check`, `ralph/check_map.py`, and the Python `unittest` suite alongside existing frontend and Rust checks, and exits 0
- [x] Tests cover the new behavior through the module's interface (static workflow contract tests for `ci.yml` invariants and tests verifying vendored integrity-checker exit semantics)
- [x] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(016)` in the code wherever it lives in code

## Compromises allowed

- [skipped] GitHub Actions referenced in `.github/workflows/ci.yml` remain on mutable version tags (`@v4`, `@v2`, `@stable`) instead of verified 40-character commit SHAs → resolved in `issues/022-pin-action-shas-and-configure-dependabot.md`

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(016)` comment, where 016 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## User stories addressed

- User story 1: As a maintainer opening a pull request against the main branch, I want CI to run once per PR update rather than twice, so that runner minutes are not wasted and PR status checks stay clean.
- User story 2: As a maintainer pushing follow-up commits to an open PR, I want stale in-progress CI runs for that PR to cancel automatically while post-merge runs on the main branch never cancel, so that PR feedback is fast and the main branch always retains a complete verification record.
- User story 3: As a maintainer using branch protection on the main branch, I want CI to preserve the exact required status check names (`x86_64-pc-windows-msvc` and `aarch64-apple-darwin`), so that branch protection continues working with zero GitHub ruleset changes.
- User story 4: As a maintainer reviewing any PR, I want CI to verify a full production frontend build in addition to frontend unit tests, backend tests, and strict backend linting on both Windows and macOS, so that bundler or platform regressions are caught before merge.
- User story 5: As a maintainer relying on agreed codebase expectations and the architecture system map, I want CI to run both the expectations checker and the vendored system-map checker early on every PR with full git history available, so that broken test citations, missing files, or invalid expectation pins fail fast before merge while non-blocking stale-card warnings remain informational.
- User story 6: As a maintainer of a public repository, I want CI and test-build workflows to declare explicit read-only token permissions, never use privileged pull-request triggers, and never reference secrets, so that external fork contributions remain strictly isolated even after approval. *(CI workflow half; test-build workflow completed in `issues/018-secret-free-test-build-and-macos-verify.md`.)*
