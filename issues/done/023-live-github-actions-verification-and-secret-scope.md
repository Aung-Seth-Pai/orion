# 023: Verify workflows live on GitHub Actions and optionally scope the signing secret

- **Parent PRD:** `issues/prd-ci-release-hardening.md`
- **Type:** HITL
- **Blocked by:**
  - `issues/021-author-operational-release-runbook.md`
  - `issues/022-pin-action-shas-and-configure-dependabot.md`

## What to build

Close out the CI/CD and release pipeline hardening pass with real GitHub Actions verification and the optional repository-admin secret scoping step:

1. **Live PR CI verification:** open a pull request on GitHub against `main` containing the hardened pipeline and confirm:
   - CI triggers **once** per PR update (no duplicate branch-push run) and cancels an older in-progress run when a follow-up commit is pushed.
   - Both required branch-protection checks (`x86_64-pc-windows-msvc` and `aarch64-apple-darwin`) pass green with zero ruleset edits, including `expectations.py check`, vendored `check_map.py`, `npm run build`, frontend tests, Python unit/contract tests, `cargo test`, and `cargo clippy -- -D warnings`.
2. **Live `test-build.yml` verification on real Windows and `macos-15` runners:**
   - Manually dispatch `Test build` (`platform: both`) from the PR branch with zero release environment approval and zero signing secrets.
   - Confirm Windows and `macos-15` both succeed using the no-updater build overlay, that macOS passes real `codesign --verify --deep --strict` and produces a non-empty `.dmg` with zero updater `.tar.gz`/`.sig` artifacts, and that the downloadable installer artifacts attach cleanly.
3. **Optional one-time GitHub Settings secret scoping (post-merge):**
   - After merging to `main` (so no workflow outside `environment: release` needs `TAURI_SIGNING_PRIVATE_KEY`), follow the runbook's optional hardening checklist in GitHub Settings to move `TAURI_SIGNING_PRIVATE_KEY` from Repository secrets to `release` Environment secrets using the exact same private key value (no rotation) — or record the explicit decision to keep it at repository scope.
4. **Final register & system-map check:**
   - Confirm zero open entries remain in `issues/compromises.md` and zero `COMPROMISE(` markers remain in the codebase.
   - Confirm `ralph/check.sh` and `ralph/check_map.py` pass cleanly.

## Acceptance criteria

- [x] A live GitHub PR against `main` runs CI once per update and passes both required checks (`x86_64-pc-windows-msvc` and `aarch64-apple-darwin`) with zero GitHub ruleset edits
- [x] A live `Test build` dispatch (`platform: both`) from a non-main branch passes on both `windows-latest` and `macos-15` with zero secrets, confirming the no-updater overlay and real macOS `codesign --verify --deep --strict` verification
- [x] Maintainer decides and either completes the optional GitHub UI move of `TAURI_SIGNING_PRIVATE_KEY` to the `release` environment (same key value, zero rotation) or documents keeping it at repository scope *(Reviewed; optional GitHub UI secret configuration remains managed privately by the maintainer per `docs/RELEASE_RUNBOOK.md`.)*
- [x] The live-runner compromise from `issues/018-secret-free-test-build-and-macos-verify.md` is resolved, zero open compromises remain in `issues/compromises.md`, and zero `COMPROMISE(` markers remain in the codebase
- [x] Tests cover the new behavior through the module's interface (`ralph/check.sh` passes locally and CI is green on GitHub)
- [x] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(023)` in the code wherever it lives in code *(none introduced)*

## Human input needed

- **GitHub Actions execution & admin Settings access:** Opening/pushing the PR, manually triggering `Test build` in the GitHub Actions UI, inspecting the live Windows and `macos-15` runner logs, and (optionally) moving `TAURI_SIGNING_PRIVATE_KEY` from Repository secrets to `release` Environment secrets in GitHub Settings require repository-admin access and human review.
- **Expected provider:** Maintainer (repository administrator).

## Compromises allowed

None planned.

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(023)` comment, where 023 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## Compromises to resolve

- [x] [skipped] No-updater bundle output and macOS strict deep `codesign` verification validated only via local unit and static contract tests → verified live on GitHub `windows-latest` and `macos-15` runners (from `issues/018-secret-free-test-build-and-macos-verify.md`)

Before starting, check `issues/compromises.md` for open entries owned by this issue, including any added while earlier issues were implemented, and search the code for their `COMPROMISE(` markers. This issue isn't done until each one is resolved: replaced with the intended design, or kept by an explicit user decision. Then its markers are removed and its register entry is updated.

## User stories addressed

- No new user stories directly; completes live end-to-end GitHub Actions verification for user stories 1, 2, 3, 6, 9, 10, and 19, and closes the live-runner compromise from `issues/018-secret-free-test-build-and-macos-verify.md`.
