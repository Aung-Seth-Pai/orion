# Orion Operational Release Runbook

This runbook is the step-by-step operational reference for cutting, verifying, publishing, and recovering Orion desktop releases for **Windows (`x86_64-pc-windows-msvc`)** and **Apple Silicon macOS (`aarch64-apple-darwin`, Track A ad-hoc signed)**.

---

## Quick Reference: Tooling & Workflows

| Purpose | Path / Entry Point | Notes |
| --- | --- | --- |
| Local version bump (Module 1) | `python scripts/release_version.py bump <X.Y.Z[-prerelease]>` | Bare semver (no leading `v`). Updates all 5 manifests surgically. |
| Local / CI preflight check (Module 1) | `python scripts/release_version.py preflight <vX.Y.Z[-prerelease]>` | Validates tag syntax, 5-manifest parity, `RELEASE_NOTES.md` line 1, and `prerelease` flag. |
| Post-build bundle & checksum CLI (Module 2) | `scripts/release_verify.py` | Subcommands: `verify-macos`, `verify-windows`, `checksums`, `download-release-asset`, `upload-release-asset`. |
| Full local verification suite | `bash ralph/check.sh` | Runs `ralph/expectations.py check`, `ralph/check_map.py`, Python `unittest`, `npm run build`, `npm test`, `cargo test`, and `cargo clippy -- -D warnings`. |
| PR CI workflow (`CI`) | `.github/workflows/ci.yml` | Required checks on PRs to `main` (plus manual dispatch): `x86_64-pc-windows-msvc`, `aarch64-apple-darwin`. Read-only, zero secrets. |
| Branch test-build workflow (`Test build`) | `.github/workflows/test-build.yml` | Manual `workflow_dispatch` from any branch. Input: `platform` (`macos`, `windows`, `both`). Zero secrets. |
| Production release workflow (`Release Orion`) | `.github/workflows/release.yml` | Triggers on pushed `v*` tags or `workflow_dispatch` with inputs `tag` and `platforms` (`both`, `windows`, `macos`). |
| Primary desktop config | `src-tauri/tauri.conf.json` | Keeps Windows auto-updater public key, endpoint, and `createUpdaterArtifacts: true` intact. |
| No-updater build overlay | `src-tauri/tauri.conf.no-updater.json` | Sets `bundle.createUpdaterArtifacts: false` for macOS releases and all `Test build` runs. |

---

## 1. One-Time Optional GitHub UI Secret Hardening

After the hardened workflow suite is merged to `main`, `TAURI_SIGNING_PRIVATE_KEY` is referenced **exclusively** by the Stage 4 `release-windows` job inside GitHub's protected `release` environment. No other workflow or job (`ci.yml`, `test-build.yml`, `preflight`, `verify`, `prepare-release`, or `release-macos`) reads any secret.

Moving `TAURI_SIGNING_PRIVATE_KEY` from **Repository secrets** to **`release` Environment secrets** ensures GitHub itself enforces that no job outside `environment: release` can ever access the Windows updater signing key.

> **Zero key rotation — zero impact on existing Windows installs:** You MUST reuse the **exact same private key value** so it continues matching `plugins.updater.pubkey` in `src-tauri/tauri.conf.json`. Do not generate a new key pair and do not edit `src-tauri/tauri.conf.json`.

### Step-by-step migration in GitHub Settings

1. Confirm the hardened workflows (using `src-tauri/tauri.conf.no-updater.json` in `.github/workflows/test-build.yml` and `release-macos`) are already merged to `main`, so no workflow outside `environment: release` still expects the secret at repository scope.
2. Locate your backed-up copy of the existing `TAURI_SIGNING_PRIVATE_KEY` private key value (GitHub does not display existing secret values after creation).
   - If you do not have the backed-up private key value handy, **stop** and leave the secret at repository scope until you have verified your backup — deleting it without the exact same value would require a breaking key rotation.
3. In GitHub, open **Settings → Environments → `release`** (create or confirm the `release` environment exists with your desired deployment protection rules).
4. Under **Environment secrets**, click **Add environment secret**:
   - **Name:** `TAURI_SIGNING_PRIVATE_KEY`
   - **Value:** paste the exact same private key value currently used for Windows releases.
   - Click **Add secret**.
5. Go to **Settings → Secrets and variables → Actions → Repository secrets** and delete the old repository-scoped `TAURI_SIGNING_PRIVATE_KEY` secret.
6. Verify on your next `Release Orion` run that:
   - `preflight`, `verify`, `prepare-release`, and `release-macos` pass with zero secret access.
   - `release-windows` prompts for `release` environment approval (if configured), signs the Windows installers, and passes `verify-windows` against `latest.json`.

---

## 2. Standard Dual-Platform Release Checklist

### Step 1: Bump version across all five manifests

From a clean feature/release branch based on up-to-date `main`, run Module 1 with a **bare semantic version** (omit the leading `v`):

```bash
python scripts/release_version.py bump 0.6.0
```

This surgically updates version strings while preserving formatting, comments, and line endings across all five version-bearing files:
- `package.json` (`version`)
- `package-lock.json` (`version` and `packages[""].version`)
- `src-tauri/Cargo.toml` (`[package].version`)
- `src-tauri/Cargo.lock` (local `orion` package entry)
- `src-tauri/tauri.conf.json` (`version`)

### Step 2: Update `RELEASE_NOTES.md`

Edit `RELEASE_NOTES.md` so the **first non-empty line** contains the exact `v*` release tag (for example, `Orion v0.6.0 — <short summary>`).

- `scripts/release_version.py preflight` enforces an exact token match on line 1 (so `v0.6.0-rc.1` will not accidentally pass for `v0.6.0`, and stale notes from an older release will fail fast).
- `prepare-release` uses the full contents of `RELEASE_NOTES.md` as the GitHub Release body.

### Step 3: Verify locally before opening a PR

Run the Module 1 preflight checker and the full local verification suite:

```bash
python scripts/release_version.py preflight v0.6.0
bash ralph/check.sh
```

Confirm both exit `0`. (`bash ralph/check.sh` runs `ralph/expectations.py check`, `ralph/check_map.py`, Python unit/contract tests in `tests/`, `npm run build`, `npm test`, `cargo test`, and `cargo clippy -- -D warnings`.)

### Step 4: Merge to `main` with green CI

1. Commit the version bump and `RELEASE_NOTES.md`, push the branch, and open a pull request targeting `main`.
2. Wait for `.github/workflows/ci.yml` (`CI`) to pass both required branch-protection checks:
   - `x86_64-pc-windows-msvc`
   - `aarch64-apple-darwin`
3. Merge the PR into `main`. (No duplicate post-merge `CI` run fires on `main`, and Stage 1 `preflight` automatically detects the passing PR `CI` run on the exact same Git tree.)

### Step 5: Push an admin-created `v*` tag from `main`

The repository's GitHub tag ruleset restricts `v*` tag creation to the repository administrator, and `.github/workflows/release.yml` intentionally **never creates tags**.

```bash
git checkout main
git pull --ff-only
git tag -a v0.6.0 -m "Orion v0.6.0"
git push origin v0.6.0
```

*(Lightweight `git tag v0.6.0` is also supported; Stage 1 peels tags to the underlying commit via `git rev-list -n 1` and verifies `git merge-base --is-ancestor` against `origin/main`.)*

### Step 6: Monitor the 4-stage `Release Orion` pipeline

Open **Actions → Release Orion** and watch the four sequential stages:

1. **Stage 1 — `preflight` (`Preflight`, `ubuntu-latest`, read-only, zero secrets):**
   - Validates strict `vX.Y.Z[-prerelease]` syntax, confirms `refs/tags/<tag>` exists on `origin`, checks out the exact tagged commit, verifies it is an ancestor of `origin/main`, runs `scripts/release_version.py preflight`, runs `ralph/expectations.py check` + `ralph/check_map.py`, and checks via GitHub Actions API whether `CI` (`ci.yml`) already passed every requested platform target on the exact same Git tree SHA (`run_verify=false` skips Stage 2; otherwise `run_verify=true`).
2. **Stage 2 — `verify` (`Verify (x86_64-pc-windows-msvc)` & `Verify (aarch64-apple-darwin)`, `contents: read`, zero secrets):**
   - Automatically skipped when Stage 1 confirmed `CI` already passed every requested target on the exact same Git tree SHA. Otherwise checks out `refs/tags/<tag>` with full history and runs `npm ci`, `npm run build`, `npm test`, Python `unittest`, `cargo test`, and `cargo clippy -- -D warnings`.
   - If verification runs and fails on either platform, the pipeline halts before entering `environment: release` or creating any Draft release.
3. **Stage 3 — `prepare-release` (`Prepare Release`, `ubuntu-latest`, `environment: release`, `contents: write`):**
   - Approve the `release` environment deployment gate if required.
   - Creates a single Draft GitHub Release titled `Orion vX.Y.Z` with `RELEASE_NOTES.md` and the auto-detected `prerelease` flag, outputting `release_id` so Windows and macOS runners never race to create duplicate drafts.
4. **Stage 4 — `release-windows` & `release-macos` (`environment: release`, `contents: write`):**
   - **`release-windows` (`windows-latest`):** builds with `src-tauri/tauri.conf.json`, `TAURI_SIGNING_PRIVATE_KEY`, and `includeUpdaterJson: true`; uploads installers, `.sig`, and `latest.json` to `release_id`; downloads `latest.json` via `scripts/release_verify.py download-release-asset`, validates installers + `latest.json` via `scripts/release_verify.py verify-windows`, generates `SHA256SUMS-windows.txt` via `scripts/release_verify.py checksums`, and uploads it via `scripts/release_verify.py upload-release-asset`.
   - **`release-macos` (`macos-15`):** builds directly with `@tauri-apps/cli` (`APPLE_SIGNING_IDENTITY: '-'` and `--config src-tauri/tauri.conf.no-updater.json`, zero signing secrets); runs `scripts/release_verify.py verify-macos` before uploading the verified `.dmg`, generates `SHA256SUMS-macos.txt` via `scripts/release_verify.py checksums`, and uploads both to `release_id` via `scripts/release_verify.py upload-release-asset`.

### Step 7: Inspect the Draft release and Publish atomically

Before clicking **Publish release**, open the Draft release in GitHub **Releases** and verify every item:

- [ ] **Title & notes:** Title is `Orion vX.Y.Z`, release notes match `RELEASE_NOTES.md`, and the **Set as a pre-release** checkbox matches whether this is a stable release (unchecked) or prerelease (checked).
- [ ] **Windows assets present:** NSIS `.exe` installer, MSI `.msi` installer, updater `.sig` file(s), `latest.json`, and `SHA256SUMS-windows.txt`.
- [ ] **`latest.json` sanity check:** `version` equals `X.Y.Z`, `platforms` contains `windows-x86_64` (with non-empty `url` and `signature`), and **no** `darwin*` / macOS entry exists.
- [ ] **macOS assets present & clean:** Apple Silicon `.dmg` installer and `SHA256SUMS-macos.txt` are present, with **zero** macOS updater archives (`.tar.gz`, `.tgz`) or macOS `.sig` files.
- [ ] **Optional hardware check (recommended for major/macOS changes):** Download the Draft `.dmg` on Apple Silicon hardware and complete the Track A launch check in [Section 5](#5-track-a-macos-verification-steps).
- [ ] **Optional local checksum spot-check:**
  - macOS / Linux: `shasum -a 256 -c SHA256SUMS-macos.txt` (or `sha256sum -c SHA256SUMS-windows.txt`)
  - Windows PowerShell: `Get-FileHash .\Orion_*_x64-setup.exe -Algorithm SHA256` and compare with `SHA256SUMS-windows.txt`.

When everything looks right, click **Publish release**. Publishing is atomic: both platforms' installers, both checksum files, and `latest.json` go live at the same instant.

---

## 3. Prerelease Flow (`-rc.N` / `-beta.N`)

Use prereleases to validate release candidates or beta builds through the real release pipeline without pushing updates to stable Windows users.

1. Bump manifests to a semver prerelease version (for example `0.6.0-rc.1` or `0.6.0-beta.1`):
   ```bash
   python scripts/release_version.py bump 0.6.0-rc.1
   ```
2. Update `RELEASE_NOTES.md` line 1 to contain the exact prerelease tag (for example `Orion v0.6.0-rc.1 — Release Candidate 1`).
3. Verify locally:
   ```bash
   python scripts/release_version.py preflight v0.6.0-rc.1
   bash ralph/check.sh
   ```
   Confirm `scripts/release_version.py preflight` reports `prerelease=true`.
4. Merge via PR to `main` (green `CI`), then push the admin-created prerelease tag:
   ```bash
   git checkout main && git pull --ff-only
   git tag -a v0.6.0-rc.1 -m "Orion v0.6.0-rc.1"
   git push origin v0.6.0-rc.1
   ```
5. Stage 1 (`preflight`) detects the hyphenated prerelease suffix and outputs `prerelease=true`. Stage 3 (`prepare-release`) automatically sets `"prerelease": true` on the GitHub Release.
6. Inspect the Draft release (confirm **Set as a pre-release** is checked) and click **Publish release**.

### Why stable Windows installs never auto-update to prereleases

`src-tauri/tauri.conf.json` configures Orion's Windows auto-updater endpoint as:

```text
https://github.com/Aung-Seth-Pai/orion/releases/latest/download/latest.json
```

GitHub's `/releases/latest` endpoint skips both **Draft** releases and **Pre-release** releases — it resolves strictly to the newest published, non-prerelease GitHub Release. As long as a prerelease stays marked as a GitHub Prerelease, existing stable Windows installs checking for updates will never receive it.

---

## 4. Staged Single-Platform Publishing & Failure Recovery

### Staged single-platform publishing or single-platform retry (`workflow_dispatch`)

You can run `.github/workflows/release.yml` (`Release Orion`) for a single platform — for example, to ship Windows first and add macOS later, or to retry one platform after a transient runner error:

1. Ensure the `v*` tag already exists on `origin` and points to a commit on `origin/main` (`workflow_dispatch` never creates tags and always checks out `refs/tags/<tag>`, never `main` HEAD).
2. Open **Actions → Release Orion → Run workflow** and set:
   - **`tag`:** exact existing release tag (e.g. `v0.6.0`)
   - **`platforms`:** choose `windows`, `macos`, or `both`
3. Only the selected platform runs in `verify` and Stage 4 (`release-windows` or `release-macos`).
4. **Safe release reuse in `prepare-release`:**
   - **If a Draft release already exists for `tag`:** `prepare-release` reuses its `release_id` and refreshes the title/body/prerelease flag from `RELEASE_NOTES.md`.
   - **If an already-published release exists for `tag` (staged second-platform addition):** `prepare-release` reuses the existing published `release_id` **without** reverting `draft` state to `true` and **without** overwriting any manual release-note edits made on GitHub.
   - **Non-colliding checksums & retries:** Windows uploads `SHA256SUMS-windows.txt` and macOS uploads `SHA256SUMS-macos.txt`. `scripts/release_verify.py upload-release-asset` clobbers only an existing asset with the exact same filename on retry, so running one platform never overwrites or removes the other platform's installers or checksums.

### Failure recovery: before publishing vs. after publishing

#### Case A: Transient CI / runner failure (code and tag are fine)
- Do **not** delete the tag or Draft.
- Trigger **Actions → Release Orion → Run workflow** with the existing `tag` and `platforms` set to the failed platform (`windows` or `macos`).
- Once green, inspect the Draft and click **Publish release**.

#### Case B: Code, manifest, or release-notes fix needed BEFORE publishing (Draft only)
Because the Draft has never been published and no user has seen it:
1. Delete the unpublished Draft release in GitHub **Releases**.
2. Delete the remote and local `v*` tag (admin permission required):
   ```bash
   git push origin :refs/tags/v0.6.0
   git tag -d v0.6.0
   ```
3. Merge your fix PR to `main` (with green `CI`).
4. Re-tag the updated `main` commit and push `v0.6.0` to trigger a fresh 4-stage run.

#### Case C: Defect discovered AFTER clicking Publish (live release)
**Never delete, move, or mutate a published `v*` tag.** Users, package caches, checksums, and Windows updater clients rely on immutable release tags.
- Fix the defect in a PR merged to `main`.
- Bump to the next patch version (`python scripts/release_version.py bump 0.6.1`), update `RELEASE_NOTES.md`, and cut a clean patch release (`v0.6.1`).

---

## 5. Track A macOS Verification Steps

Orion ships on Apple Silicon macOS (`aarch64-apple-darwin`, macOS 11+) under **Track A** (ad-hoc signed, unnotarized, manual `.dmg` updates; no macOS in-app auto-updater).

### What CI verifies automatically (`macos-15`)

Both `.github/workflows/test-build.yml` (`Test build`) and `.github/workflows/release.yml` (`release-macos`) build with:
- `APPLE_SIGNING_IDENTITY: '-'` (ad-hoc signature required for Apple Silicon kernels to execute the binary)
- `--config src-tauri/tauri.conf.no-updater.json` (disables `bundle.createUpdaterArtifacts`)

Immediately after bundling, both workflows run:

```bash
python3 scripts/release_verify.py verify-macos "src-tauri/target/aarch64-apple-darwin/release/bundle"
```

This fails the build unless **all three** hold:
1. At least one non-empty `.dmg` exists.
2. Zero unexpected macOS updater/signature artifacts (`.tar.gz`, `.tgz`, or `.sig` outside `.app`) were emitted.
3. Every `.app` bundle passes strict deep signature verification:
   ```bash
   codesign --verify --deep --strict --verbose=2 <path-to-Orion.app>
   ```

### What a human verifies on Apple Silicon hardware

You can test either a pre-merge branch artifact or a Draft release `.dmg`:

- **From any branch before release (zero secrets, no `release` environment approval):**
  1. Go to **Actions → Test build → Run workflow** (`.github/workflows/test-build.yml`).
  2. Pick the target branch and set input `platform` to `macos` (or `both`).
  3. Download the `orion-macos` artifact (retained for 14 days) and extract the `.dmg`.
- **From a Draft release before clicking Publish:**
  1. Download the `.dmg` and `SHA256SUMS-macos.txt` from the Draft GitHub Release.
  2. Verify the checksum in Terminal:
     ```bash
     shasum -a 256 -c SHA256SUMS-macos.txt
     ```

Then verify install and launch on an Apple Silicon Mac:

1. Open the `.dmg` and drag **Orion** into `/Applications` (if an older copy exists, choose **Replace**, not Keep Both).
2. *(Optional Terminal check)* Confirm the installed bundle signature is intact:
   ```bash
   codesign --verify --deep --strict --verbose=2 /Applications/Orion.app
   ```
3. Attempt to launch **Orion**. Because Track A builds are not notarized by Apple, macOS blocks the first launch with *"Apple could not verify 'Orion' is free of malware"*:
   - Click **Cancel** (do **not** click Move to Trash).
   - Open **System Settings → Privacy & Security** and scroll to **Security**.
   - Click **Open Anyway** next to *"Orion was blocked to protect your Mac"*, authenticate, and confirm **Open**.
   *(Note: Apple removed right-click → Open in macOS 15 Sequoia, and `xattr` clearing alone is often insufficient; **Open Anyway** records explicit Gatekeeper approval for that installed copy.)*
4. Smoke-test core functionality:
   - Menu bar tray icon appears and opens the dashboard.
   - Global Spotlight shortcut (`⌥⌘O`) opens and closes quick search.
   - Launching a workspace resource/link/folder and running a macOS script (`zsh`/`bash`/`python3`/`node`) works cleanly.
   - Timer completes with alert banner and backup export/import works.
   - Subsequent launches open immediately without a Gatekeeper prompt.
