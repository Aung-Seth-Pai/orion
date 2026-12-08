# Orion CI/CD & Cross-Platform Release Pipeline Hardening

## Problem Statement

Orion ships as a local-first desktop workspace launcher and focus timer for both Windows (x86_64) and macOS (Apple Silicon, Track A ad-hoc signed). While the application codebase now has a strong characterization test suite, strict webview security, and cohesive domain modules, the surrounding CI/CD and release pipeline has accumulated operational, security, and reliability gaps that make every PR noisier and every release riskier:

1. **Duplicate and incomplete CI runs:** The continuous integration workflow triggers on both pushes to every branch and pull requests, running redundant builds on every PR update. Meanwhile, CI checks TypeScript types without verifying a full production frontend bundle build, and does not enforce repository integrity checks (expectations pinning and system-map citation validity) because the system-map checker is not vendored in the repository.
2. **Ungated, race-prone live releases:** Pushing a release tag builds and publishes a live GitHub Release immediately without re-running tests, clippy, or frontend builds, without verifying version parity across manifests and release notes, and without using the protected release environment or build caches. Because Windows and macOS runners publish independently in parallel, whichever finishes first exposes a half-complete live release — and Windows auto-updater users immediately receive a live updater manifest before both platforms finish or a human can verify the assets.
3. **Broken manual release dispatch under the protected tag ruleset:** The repository's tag ruleset restricts tag creation to the repository administrator, yet the manual release workflow claims it can create missing tags and checks out the default branch instead of the target tag's commit — risking silently building the wrong commit or failing on tag creation.
4. **Over-broad secret exposure and supply-chain risk:** Third-party GitHub Actions are referenced by mutable tags rather than immutable commit SHAs, workflows omit explicit least-privilege token permissions, and both macOS release builds and ad-hoc test builds require the production Windows updater signing key solely because updater artifact generation is globally enabled in the desktop app configuration — even though macOS Track A never participates in the in-app updater and test builds never publish updates. That also clutters macOS releases with unusable updater archives.
5. **Manual, error-prone release preparation:** Cutting a release requires manually editing multiple version manifests (one lockfile has already drifted behind the current release version) and keeping the release notes header aligned, with no documented runbook covering normal releases, prereleases, staged single-platform releases, or recovery.

## Solution

Harden Orion's continuous integration, test-build, and release pipelines across Windows (x86_64) and macOS (Apple Silicon, Track A) while keeping the repository's existing branch ruleset, tag ruleset, protected release environment, and existing Windows auto-updater compatibility completely intact.

After this work:
- Pull requests run once per update with no duplicate branch-push builds, preserving the exact required status checks for Windows and macOS while enforcing full frontend builds, vendored repository integrity checks, and release-tooling tests.
- Every workflow enforces least-privilege permissions, zero secret access on pull requests or test builds, and immutable 40-character commit SHA pinning with automated dependency update PRs for GitHub Actions.
- Production releases flow through four isolated stages — preflight validation, secret-free cross-platform verification, idempotent single-Draft preparation, and platform publishing — so no signing secret is ever exposed to test execution, no broken build can create a release, and no live update reaches Windows users until the maintainer inspects the Draft release and clicks Publish atomically.
- The Windows updater signing key is isolated exclusively to the Windows release publishing job inside the protected release environment, while macOS releases produce only a clean, verified ad-hoc signed disk image and test builds run from any branch with zero secrets.
- A single version-and-preflight utility and a step-by-step release runbook keep local release preparation and automated CI preflight permanently synchronized.

## User Stories

### Continuous Integration & Repository Integrity

1. As a maintainer opening a pull request against the main branch, I want CI to run once per PR update rather than twice, so that runner minutes are not wasted and PR status checks stay clean.
2. As a maintainer pushing follow-up commits to an open PR, I want stale in-progress CI runs for that PR to cancel automatically while post-merge runs on the main branch never cancel, so that PR feedback is fast and the main branch always retains a complete verification record.
3. As a maintainer using branch protection on the main branch, I want CI to preserve the exact required status check names (`x86_64-pc-windows-msvc` and `aarch64-apple-darwin`), so that branch protection continues working with zero GitHub ruleset changes.
4. As a maintainer reviewing any PR, I want CI to verify a full production frontend build in addition to frontend unit tests, backend tests, and strict backend linting on both Windows and macOS, so that bundler or platform regressions are caught before merge.
5. As a maintainer relying on agreed codebase expectations and the architecture system map, I want CI to run both the expectations checker and the vendored system-map checker early on every PR with full git history available, so that broken test citations, missing files, or invalid expectation pins fail fast before merge while non-blocking stale-card warnings remain informational.
6. As a maintainer of a public repository, I want CI and test-build workflows to declare explicit read-only token permissions, never use privileged pull-request triggers, and never reference secrets, so that external fork contributions remain strictly isolated even after approval.

### Supply-Chain Security & Secret Isolation

7. As a maintainer hardening the software supply chain, I want every GitHub Action across all workflows pinned to a full 40-character commit SHA with a human-readable version comment, so that upstream tag hijacking cannot inject untrusted code into CI or signed releases.
8. As a maintainer keeping pinned actions current without manual drudgery, I want automated dependency update checks configured for GitHub Actions, so that SHA updates arrive as reviewable pull requests.
9. As a maintainer protecting the Windows auto-updater signing key, I want the signing key passed only to the Windows release-publishing job inside the protected `release` environment — never to CI, never to test builds, and never to macOS release runners — so that the blast radius of the private key is minimized without rotating the key or breaking existing Windows installs.
10. As a developer testing an in-progress feature branch on a Mac or Windows machine, I want to trigger the manual test-build workflow from any branch without requiring release environment approval or any signing secrets, so that real-hardware testing stays fast and frictionless.
11. As a macOS user downloading a Track A release, I want the GitHub Release to contain only the clean ad-hoc signed disk image (and checksum file) without unusable updater archives or signatures, so that the release assets match how macOS installation and manual updates actually work.

### Release Preflight, Gating & Publishing

12. As a maintainer preparing a release locally, I want a single version-bump command that validates semantic versioning and updates all version-bearing frontend, Rust, lockfile, and desktop app manifests consistently, so that manifest versions never drift apart.
13. As a maintainer pushing an admin-created `v*` tag, I want a fast preflight job to fail before booting Windows or macOS runners if the tag is malformed or missing, if the tagged commit is not on the main branch, if any manifest or Rust lockfile version disagrees with the tag, if the release notes are missing or do not name the exact version tag on line one, or if repository integrity checks fail, so that broken or stale releases are caught in seconds.
14. As a maintainer shipping a release, I want tests, strict clippy linting, and the production frontend build to pass on every targeted platform in a secret-free verification stage before the release environment is entered or any draft release is created, so that failing code never touches signing credentials or creates orphan drafts.
15. As a maintainer cutting a dual-platform release, I want the workflow to pre-create a single Draft GitHub Release before parallel Windows and macOS builds fan out, so that parallel runners never race to create duplicate draft releases and existing Windows users never receive an updater manifest until I click Publish atomically.
16. As a maintainer cutting a prerelease such as a release candidate or beta tag, I want the workflow to automatically mark the GitHub Release as a prerelease when the version tag contains a prerelease hyphen suffix, so that stable Windows installs querying the latest stable updater endpoint never auto-update to prereleases.
17. As a maintainer doing a staged release (for example shipping Windows first and adding macOS later) or retrying a single failed platform, I want manual release dispatch to require an already-existing `v*` tag, check out that exact tag's commit rather than the default branch head, run verification and build only for the selected platform(s), and reuse an existing Draft or already-published release without reverting a published release to draft or overwriting manual release-note edits.
18. As a maintainer relying on repeatable builds, I want release builds to use clean lockfile installs and Rust build caching, so that release dependencies match tested lockfiles and release build times stay fast.

### Post-Build Verification, Checksums & Operations

19. As a maintainer publishing unsigned indie installers on macOS, I want both release builds and test builds to verify the built application's ad-hoc signature with strict deep signature verification and confirm the disk image exists and is non-empty, so that a silently unsigned Apple Silicon binary that crashes on launch can never be published.
20. As a maintainer publishing Windows auto-updates, I want the Windows release job to verify that the installers and signature files are non-empty and that the generated updater metadata parses cleanly with the exact release version, a valid Windows x86_64 target entry, a non-empty signature, and no macOS entry, so that a broken updater manifest can never be published.
21. As a security-conscious user installing an unsigned desktop build, I want per-platform SHA-256 checksum files attached to each GitHub Release, so that I can verify installer integrity and staged platform additions never overwrite the other platform's checksums.
22. As a maintainer cutting releases infrequently, I want a concise, exact release runbook documenting standard releases, prereleases, staged platform publishing, failure recovery, draft inspection, atomic publishing, and the optional one-time step to move the signing secret into the `release` environment, so that every release follows the same reliable checklist.

## Implementation Decisions

### Module 1: Release Version & Preflight Tooling
- Build a zero-dependency, cross-platform Python CLI module that serves as the single source of truth for version bumping and preflight validation.
- **Interface — Version Bump:** Accepts a bare semantic version (`X.Y.Z` or `X.Y.Z-prerelease`, rejecting leading `v` or invalid semver). Surgically updates the version field in the frontend package manifest, the frontend lockfile root metadata, the Rust package manifest, the Orion root package entry in the Rust lockfile, and the desktop application configuration, preserving existing formatting and line endings. Also syncs any currently drifted lockfile root version during the pass.
- **Interface — Preflight Check:** Accepts a `v*` release tag, validates strict semantic version tag syntax, extracts the expected version string, and verifies exact version equality across the frontend package manifest, Rust package manifest, Rust lockfile root entry, desktop app configuration, and tag. Also verifies that the release notes document exists, is non-empty, and contains the exact `v*` tag on its first non-empty line. Emits clear diagnostic errors on mismatch and reports whether the tag is a prerelease (presence of a hyphen after the core `X.Y.Z` tuple).
- Uses only the Python standard library so it runs identically on Ubuntu, Windows, and macOS runners without extra package installation.

### Module 2: Release Bundle Verification & Checksum Tooling
- Build a zero-dependency, cross-platform Python CLI module encapsulating post-build artifact verification and deterministic checksum generation.
- **Interface — Windows Verification:** Given a release bundle output directory, the expected semantic version, and the updater metadata file, confirms that the NSIS installer, MSI installer, and updater signature artifacts exist and are non-empty; parses the updater metadata JSON and asserts exact version match, presence of the Windows x86_64 platform entry with non-empty download URL and non-empty signature, and absence of any macOS platform entry.
- **Interface — macOS Verification:** Given a release bundle output directory and an injectable signature-checker command (defaulting to the platform's strict deep code-signature verification tool), confirms the disk image exists and is non-empty, confirms no unused macOS updater tarball or signature artifacts were generated, and runs strict deep signature verification against the built application bundle.
- **Interface — Checksum Generation:** Given a set of produced installer files and an output path, writes lowercase SHA-256 digests in standard two-space format sorted deterministically by basename so per-platform checksum files (`SHA256SUMS-windows.txt` and `SHA256SUMS-macos.txt`) never collide or overwrite each other during parallel or staged releases.

### Module 3: Vendored Repository Integrity Checkers
- Vendor the system-map verification script and its shared QA context helper into the repository's local tooling directory alongside the existing expectations guard script, with no external skill-folder dependency.
- Keep existing exit semantics: hard-fail (non-zero) on missing map commit ancestry, missing tracked files, missing test files or test symbols, uncited contract claims, or invalid expectation pins; warn (exit zero) on stale module cards or unmapped source files so intermediate PRs before a QA review are not blocked.
- Register the new release-tooling Python scripts appropriately with the system-map coverage rules so CI runs cleanly with no unexpected warnings.

### Module 4: Workflow Suite, Build Override & Supply-Chain Configuration
- **No-Updater Build Override:** Introduce a minimal desktop build configuration overlay that sets updater artifact creation to disabled. The primary desktop application configuration (including the auto-updater public key, update endpoint URL, and enabled updater artifacts) remains completely unchanged to preserve full backward compatibility with existing Windows installs. Pass this overlay via the Tauri CLI configuration flag on macOS release builds and all test-build runs so those builds never require the private signing key and never emit unused updater archives.
- **CI Workflow:**
  - Trigger on pull requests targeting the main branch, pushes to the main branch, and manual dispatch.
  - Concurrency group scoped by workflow and ref, canceling in-progress runs only for pull requests and never for pushes to the main branch.
  - Top-level explicit read-only contents permission; zero secrets.
  - Preserve the exact two matrix job display names (`x86_64-pc-windows-msvc` on Windows and `aarch64-apple-darwin` on Apple Silicon macOS) to match active branch ruleset checks without ruleset edits.
  - Checkout with full git history depth so system-map ancestry checks succeed.
  - Run expectations validation and system-map validation immediately after checkout for fast failure, followed by clean dependency install, full production frontend build, frontend unit tests, release-tooling Python unit tests, backend tests, and strict backend clippy across all targets.
- **Release Workflow:**
  - Trigger on admin-pushed `v*` tags (defaults to both platforms) and manual dispatch requiring an existing `v*` tag input and a platform selector (`both`, `windows`, `macos`). Remove any claim or behavior that attempts to create `v*` tags via the workflow token.
  - Top-level explicit read-only contents permission; write permission scoped strictly to the release-preparation and release-publishing jobs.
  - **Stage 1 — Preflight (Linux, read-only, no secrets):** Validates tag format and existence on the remote, verifies the tagged commit is an ancestor of the main branch, runs the Release Version & Preflight Tooling check against the checked-out tag commit, runs expectations and system-map checks, and outputs normalized tag, version, prerelease flag, and target platform matrix.
  - **Stage 2 — Verify (selected platform(s), read-only, no secrets):** Checks out the exact tag ref, restores npm and Rust caches, and runs clean frontend install, full frontend build, frontend tests, release-tooling unit tests, backend tests, and strict backend clippy. No release environment or signing secret is accessible in this stage.
  - **Stage 3 — Prepare Release (Linux, `release` environment, contents write):** Checks whether a GitHub Release (draft or published) already exists for the tag. If none exists, creates a single Draft release with the tag, release title, release notes body, and auto-detected prerelease flag. If a Draft already exists, reuses its release ID and refreshes the body from the release notes. If a published release already exists (staged second-platform addition), reuses its release ID without reverting draft state or overwriting release notes. Outputs the single release ID so parallel runners never race to create duplicate drafts.
  - **Stage 4 — Release Build & Publish (selected platform(s), `release` environment, contents write):** Checks out the exact tag ref, uses clean lockfile install and Rust build caching, and builds the platform bundle uploading assets to the prepared release ID. Only the Windows runner receives the updater signing private key and generates/uploads the updater manifest; the macOS runner applies the ad-hoc signing identity (`-`) and the no-updater build override. Each platform runs its post-build verification check from Module 2, generates its per-platform SHA-256 checksum file, and uploads the checksum file to the same release ID.
- **Test-Build Workflow:**
  - Trigger on manual dispatch from any branch with platform selection (`macos`, `windows`, `both`).
  - Top-level explicit read-only contents permission; zero secrets; uses the no-updater build override on all platforms.
  - Keeps build-only speed (no test/clippy re-run) while adding the macOS strict deep signature verification check before uploading installer artifacts with 14-day retention.
- **Action Pinning & Dependabot:**
  - Pin every GitHub Action reference across all three workflows to its full 40-character commit SHA with a trailing version comment.
  - Add a Dependabot configuration monitoring GitHub Actions weekly so pinned SHAs stay up to date via reviewable PRs.

### Module 5: Release Runbook Documentation
- Author a dedicated operational release runbook covering:
  - One-time optional GitHub UI hardening note to migrate the signing secret from repository scope to the `release` environment scope (same key value, zero rotation).
  - Standard dual-platform release flow (local version bump, release notes update, PR + green CI on main, admin-pushed annotated/lightweight `v*` tag, monitoring the 4-stage pipeline, inspecting the Draft release assets/checksums/updater JSON, atomic click to Publish).
  - Prerelease flow (`vX.Y.Z-rc.N` / `-beta.N`) and why stable Windows auto-updater users remain unaffected.
  - Staged single-platform publishing and single-platform retry via manual workflow dispatch.
  - Track A macOS verification steps and post-release recovery (deleting an unpublished draft + re-tagging vs cutting a patch release once published).

## Testing Decisions

- **Testing Philosophy:** Every test validates external behavior through a module's public CLI or file-contract interface rather than internal helper implementation details, using isolated temporary workspaces/fixtures for file-mutating tools and static structural parsing for workflow contracts.
- **Modules Under Automated Test:**
  1. **Release Version & Preflight Tooling:** Python unit tests covering valid/invalid semver and tag formats, prerelease detection, surgical version bumping across all five manifests (verifying unrelated keys, formatting, and line endings stay intact), parity check passing on synchronized fixtures, parity check failing with clear diagnostics when any single manifest or lockfile drifts, and release notes validation failing when missing, empty, or referencing a stale version on line one.
  2. **Release Bundle Verification & Checksum Tooling:** Python unit tests covering Windows bundle verification (happy path with valid updater JSON, missing installer, empty file, version mismatch, missing Windows target, empty signature, unexpected macOS target), macOS bundle verification (happy path with mocked strict signature verifier, failing signature exit code, missing disk image, failure when unexpected updater archive or signature is present), and deterministic SHA-256 checksum output formatting and ordering.
  3. **Workflow Suite & Supply-Chain Contracts:** Static contract tests (written in Python or Rust, following the repository's existing security-configuration test pattern) that parse all three workflow files, the no-updater config overlay, and the Dependabot configuration to assert:
     - Explicit top-level read-only permissions on every workflow and write permissions scoped strictly to release publishing jobs.
     - Zero uses of privileged pull-request triggers.
     - Every external action reference is pinned to a 40-character hexadecimal commit SHA.
     - CI triggers exclude non-main branch pushes, enable full checkout history, cancel in-progress PR runs without canceling main runs, and preserve the exact required check names `x86_64-pc-windows-msvc` and `aarch64-apple-darwin`.
     - Test-build workflow references zero secrets and applies the no-updater build override.
     - Release workflow gates publishing behind preflight and secret-free verification, never runs unpinned `npm install`, checks out the exact tag ref, scopes the `release` environment and signing secret exclusively to the Windows release publishing job, and leaves the primary desktop updater public key and endpoint untouched.
- **Prior Art in Codebase:**
  - The existing backend security configuration contract test suite demonstrates the exact pattern used in this repository for asserting JSON/config security invariants automatically in CI.
  - The existing expectations guard script demonstrates the repository's zero-dependency cross-platform Python CLI style (including Windows UTF-8/LF console handling).
- **CI Integration:** The new Python unit tests and workflow contract tests run inside both the local verification loop and CI on Windows and macOS so workflow regressions fail before merge.

## Out of Scope

- Apple Developer ID code signing, Apple notarization, stapling, or enabling macOS in-app auto-updates (Track B remains deferred).
- Windows EV/Authenticode code signing certificates (SmartScreen warning remains documented for indie builds).
- Intel macOS (`x86_64-apple-darwin`) or Linux build targets.
- Rotating the existing Tauri updater signing key pair or altering the Windows updater endpoint URL.
- Modifying the GitHub repository's active branch ruleset, tag ruleset, or required status check names.
- Automated enforcement of N1 frontend bundle-size budgets or N2 wall-clock build-time budgets in CI (both remain manual QA checks, with bundle sizes visible in CI build logs).
- Automated changelog generation from git commits (curated human-written release notes remain the source of truth).

## Further Notes

- **No open product or design questions remain** from the design interview.
- **One-time optional GitHub UI follow-up (post-merge):** Once the no-updater build override lands on the main branch and neither macOS releases nor test builds need the signing key, the maintainer may optionally move the existing `TAURI_SIGNING_PRIVATE_KEY` secret from Repository secrets to `release` Environment secrets in GitHub Settings using the exact same private key value (no key rotation). This ensures GitHub itself enforces that no job outside `environment: release` can ever read the secret.
- **Action SHA verification at implementation time:** When pinning third-party actions to 40-character commit SHAs, each SHA must be resolved directly from the upstream release tag (and verified against the exact `tauri-action` support for uploading to a pre-created `releaseId` with `includeUpdaterJson: true` on Draft releases) rather than guessed.
- **Existing expectations preservation:** Existing desktop application behavior expectations (`E1`–`E10`) and non-functional budgets (`N1`–`N4`) remain intact; this pass strengthens `N4` (cross-platform CI health) without weakening any existing feedback loop.
