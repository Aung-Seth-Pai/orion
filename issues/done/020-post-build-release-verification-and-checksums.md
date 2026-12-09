# 020: Add post-build release bundle verification and per-platform SHA-256 checksums

- **Parent PRD:** `issues/prd-ci-release-hardening.md`
- **Type:** AFK
- **Blocked by:** `issues/019-gated-four-stage-release-pipeline.md`

## What to build

Complete Module 2 (Release Bundle Verification & Checksum Tooling) and wire post-build artifact verification and deterministic per-platform SHA-256 checksum generation/upload into Stage 4 of `.github/workflows/release.yml`:

1. **Windows bundle & updater-manifest verification CLI** (PRD Module 2 — Interface: Windows Verification):
   - Extend the Module 2 zero-dependency Python CLI (started in `issues/018-secret-free-test-build-and-macos-verify.md`) with a Windows verification subcommand.
   - Given a release bundle output directory, the expected semantic version, and the updater metadata JSON file (`latest.json`), assert that the NSIS installer (`.exe`), MSI installer (`.msi`), and updater signature (`.sig`) artifacts exist and are non-empty.
   - Parse the updater metadata JSON and assert exact version match, presence of the Windows x86_64 target entry with a non-empty download URL and non-empty signature, and absence of any macOS (`darwin*`) platform entry.
2. **Deterministic SHA-256 checksum generator CLI** (PRD Module 2 — Interface: Checksum Generation):
   - Add a checksum subcommand to Module 2 that takes produced installer files and an output path and writes lowercase hex SHA-256 digests in standard two-space format (`<sha256>  <basename>`), sorted deterministically by basename with LF line endings.
3. **Wire verification & checksum upload into `.github/workflows/release.yml` Stage 4** (PRD Module 4 — Release Workflow Stage 4):
   - On the **macOS** Stage 4 release job: run Module 2's macOS verification check (non-empty `.dmg`, no unused `.tar.gz`/`.sig` updater artifacts, strict deep `codesign` verification on `.app`), generate `SHA256SUMS-macos.txt` for the `.dmg`, and upload it (clobbering any prior file of the same name on retry) to the prepared release ID from Stage 3.
   - On the **Windows** Stage 4 release job: run Module 2's Windows verification check against the bundle directory and generated/uploaded `latest.json` (confirming NSIS, MSI, `.sig`, exact version, valid Windows x86_64 entry, non-empty signature, and zero macOS entries), generate `SHA256SUMS-windows.txt` for the Windows installers, and upload it to the same prepared release ID so parallel or staged runs never collide or overwrite the other platform's checksums.
4. **Unit & workflow contract tests** (PRD Testing Decisions):
   - Add Python `unittest` coverage for Windows bundle verification (happy path, missing installer, empty file, version mismatch, missing Windows target, empty URL or signature, unexpected macOS target) and deterministic SHA-256 checksum formatting and ordering.
   - Extend the static workflow contract tests to assert Stage 4 runs macOS and Windows post-build verification and generates/uploads `SHA256SUMS-macos.txt` and `SHA256SUMS-windows.txt`.

## Acceptance criteria

- [x] Module 2's Windows verification CLI confirms non-empty NSIS, MSI, and `.sig` files and validates `latest.json` for exact version match, valid Windows x86_64 target with non-empty URL and signature, and absence of any macOS target
- [x] Module 2's checksum CLI writes deterministic lowercase SHA-256 digests in standard two-space `<hash>  <basename>` format sorted by basename
- [x] `.github/workflows/release.yml` Stage 4 runs Module 2 macOS verification + generates/uploads `SHA256SUMS-macos.txt` on macOS, and runs Module 2 Windows verification + generates/uploads `SHA256SUMS-windows.txt` on Windows, both targeting the single prepared release ID
- [x] Tests cover the new behavior through the module's interface (Windows verifier happy & error cases, deterministic checksum formatting/sorting, and static `release.yml` Stage 4 contract assertions) and pass in `ralph/check.sh`
- [x] Every compromise made in this issue is recorded in `issues/compromises.md`, and marked `COMPROMISE(020)` in the code wherever it lives in code

## Compromises allowed

None planned.

If you make any compromise, planned or not, record it in `issues/compromises.md`. Wherever it lives in code, mark it with a `COMPROMISE(020)` comment, where 020 is this issue's number. Compromises that don't live in one spot, such as a stack or architecture choice, still go in the register, with the affected modules listed. Don't leave an unrecorded compromise.

## Compromises to resolve

- [x] [skipped] Stage 4 release jobs do not yet run post-build Windows/macOS bundle verification or upload per-platform SHA-256 checksum files → wired into Stage 4 of `.github/workflows/release.yml` (from `issues/019-gated-four-stage-release-pipeline.md`)

Before starting, check `issues/compromises.md` for open entries owned by this issue, including any added while earlier issues were implemented, and search the code for their `COMPROMISE(` markers. This issue isn't done until each one is resolved: replaced with the intended design, or kept by an explicit user decision. Then its markers are removed and its register entry is updated.

## User stories addressed

- User story 11: As a macOS user downloading a Track A release, I want the GitHub Release to contain only the clean ad-hoc signed disk image (and checksum file) without unusable updater archives or signatures, so that the release assets match how macOS installation and manual updates actually work.
- User story 19: As a maintainer publishing unsigned indie installers on macOS, I want both release builds and test builds to verify the built application's ad-hoc signature with strict deep signature verification and confirm the disk image exists and is non-empty, so that a silently unsigned Apple Silicon binary that crashes on launch can never be published.
- User story 20: As a maintainer publishing Windows auto-updates, I want the Windows release job to verify that the installers and signature files are non-empty and that the generated updater metadata parses cleanly with the exact release version, a valid Windows x86_64 target entry, a non-empty signature, and no macOS entry, so that a broken updater manifest can never be published.
- User story 21: As a security-conscious user installing an unsigned desktop build, I want per-platform SHA-256 checksum files attached to each GitHub Release, so that I can verify installer integrity and staged platform additions never overwrite the other platform's checksums.
