#!/usr/bin/env python3
"""Orion release bundle verification, checksum, and release-asset CLI (Module 2).

Zero-dependency, cross-platform Python 3.8+ standard-library tool for verifying
built desktop installer bundles, generating deterministic per-platform SHA-256
checksum files, and transferring assets against a prepared GitHub Release ID.

Usage:
  python scripts/release_verify.py verify-macos <bundle_dir> [--codesign-cmd <arg> ...] [--json]
  python scripts/release_verify.py verify-windows <bundle_dir> --expected-version <ver> --updater-json <path> [--json]
  python scripts/release_verify.py checksums --output <path> <file> [<file> ...] [--json]
  python scripts/release_verify.py download-release-asset --release-id <id> --name <asset> --output <path>
  python scripts/release_verify.py upload-release-asset --release-id <id> --file <path> [--name <asset>] [--content-type <mime>]
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

# Windows consoles and pipes often aren't UTF-8 and default to CRLF; force UTF-8 + LF.
for _stream in (sys.stdout, sys.stderr):
    try:
        _stream.reconfigure(encoding="utf-8", errors="replace", newline="\n")
    except (AttributeError, ValueError):
        pass

# COMPROMISE(018): Default strict deep `codesign` verification is validated via
# local mocked unit tests on Windows and verified live on GitHub's `macos-15`
# runner in issues/023-live-github-actions-verification-and-secret-scope.md.
DEFAULT_CODESIGN_CMD = ("codesign", "--verify", "--deep", "--strict", "--verbose=2")

UNEXPECTED_MACOS_UPDATER_SUFFIXES = (".tar.gz", ".tgz", ".sig")
HASH_CHUNK_SIZE = 65536
GITHUB_API_VERSION = "2022-11-28"
USER_AGENT = "orion-release-verify"


def _scan_macos_bundle_dir(
    bundle_dir: Path,
) -> tuple[list[Path], list[Path], list[Path]]:
    """Walk bundle_dir without descending into .app bundles.

    Returns sorted (dmg_files, app_bundles, unexpected_updater_files).
    """
    dmg_files: list[Path] = []
    app_bundles: list[Path] = []
    unexpected_files: list[Path] = []

    for dirpath, dirnames, filenames in os.walk(bundle_dir):
        current = Path(dirpath)
        dirnames.sort()
        filenames.sort()

        # Record .app directories and do not descend inside them so bundle internals
        # are never misclassified as top-level updater artifacts.
        kept_dirs: list[str] = []
        for dirname in dirnames:
            if dirname.lower().endswith(".app"):
                app_bundles.append((current / dirname).resolve())
            else:
                kept_dirs.append(dirname)
        dirnames[:] = kept_dirs

        for filename in filenames:
            lower = filename.lower()
            full_path = (current / filename).resolve()
            if lower.endswith(".dmg"):
                dmg_files.append(full_path)
            elif lower.endswith(UNEXPECTED_MACOS_UPDATER_SUFFIXES):
                unexpected_files.append(full_path)

    dmg_files.sort()
    app_bundles.sort()
    unexpected_files.sort()
    return dmg_files, app_bundles, unexpected_files


def _scan_windows_bundle_dir(
    bundle_dir: Path,
) -> tuple[list[Path], list[Path], list[Path]]:
    """Walk Windows bundle_dir and return sorted (nsis_exe_files, msi_files, sig_files)."""
    nsis_files: list[Path] = []
    msi_files: list[Path] = []
    sig_files: list[Path] = []

    for dirpath, dirnames, filenames in os.walk(bundle_dir):
        current = Path(dirpath)
        dirnames.sort()
        filenames.sort()
        for filename in filenames:
            lower = filename.lower()
            full_path = (current / filename).resolve()
            if lower.endswith(".exe"):
                nsis_files.append(full_path)
            elif lower.endswith(".msi"):
                msi_files.append(full_path)
            elif lower.endswith(".sig"):
                sig_files.append(full_path)

    nsis_files.sort()
    msi_files.sort()
    sig_files.sort()
    return nsis_files, msi_files, sig_files


def _resolve_command(cmd: list[str]) -> list[str]:
    if not cmd:
        return cmd
    executable = cmd[0]
    if os.path.sep not in executable and (
        os.path.altsep is None or os.path.altsep not in executable
    ):
        found = shutil.which(executable)
        if found:
            return [found, *cmd[1:]]
    return cmd


def cmd_verify_macos(
    bundle_dir: Path,
    *,
    codesign_cmd: list[str] | None = None,
    as_json: bool = False,
) -> int:
    resolved_dir = bundle_dir.resolve()
    if not resolved_dir.is_dir():
        print(
            f"macOS bundle verification failed: bundle directory not found: {resolved_dir}",
            file=sys.stderr,
        )
        return 1

    dmg_files, app_bundles, unexpected_files = _scan_macos_bundle_dir(resolved_dir)
    errors: list[str] = []

    if not dmg_files:
        errors.append(f"No .dmg installer found under {resolved_dir}.")
    else:
        for dmg in dmg_files:
            size = dmg.stat().st_size
            if size <= 0:
                rel = dmg.relative_to(resolved_dir)
                errors.append(f"Installer .dmg is empty (0 bytes): {rel}.")

    for extra in unexpected_files:
        rel = extra.relative_to(resolved_dir)
        errors.append(
            f"Unexpected macOS updater/signature artifact present: {rel} "
            "(ensure no-updater config overlay disables bundle.createUpdaterArtifacts)."
        )

    effective_cmd = list(codesign_cmd) if codesign_cmd else list(DEFAULT_CODESIGN_CMD)
    resolved_cmd = _resolve_command(effective_cmd)

    if not app_bundles:
        errors.append(
            f"No .app bundle directory found under {resolved_dir} for signature verification."
        )
    else:
        for app_path in app_bundles:
            full_cmd = [*resolved_cmd, str(app_path)]
            try:
                proc = subprocess.run(
                    full_cmd,
                    capture_output=True,
                    text=True,
                    encoding="utf-8",
                    errors="replace",
                    check=False,
                )
            except OSError as exc:
                errors.append(
                    f"Failed to execute signature verifier {effective_cmd[0]!r} for {app_path.name}: {exc}"
                )
                continue

            if proc.returncode != 0:
                detail = (proc.stderr or proc.stdout or "").strip()
                suffix = f": {detail}" if detail else ""
                errors.append(
                    f"Signature verification failed for {app_path.name} "
                    f"(exit code {proc.returncode}){suffix}"
                )

    if errors:
        print(f"macOS bundle verification failed for {resolved_dir}:", file=sys.stderr)
        for err in errors:
            print(f"  - {err}", file=sys.stderr)
        return 1

    result = {
        "bundle_dir": str(resolved_dir),
        "dmg_files": [str(p) for p in dmg_files],
        "app_bundles": [str(p) for p in app_bundles],
        "codesign_command": effective_cmd,
    }
    if as_json:
        print(json.dumps(result, indent=2))
    else:
        print(f"macOS bundle verification passed: {resolved_dir}")
        for dmg in dmg_files:
            print(f"  ok  .dmg: {dmg.relative_to(resolved_dir)} ({dmg.stat().st_size} bytes)")
        for app_path in app_bundles:
            print(f"  ok  .app signature: {app_path.relative_to(resolved_dir)}")
        print("  ok  no unexpected macOS updater (.tar.gz/.tgz/.sig) artifacts")
    return 0


def cmd_verify_windows(
    bundle_dir: Path,
    *,
    expected_version: str,
    updater_json: Path,
    as_json: bool = False,
) -> int:
    resolved_dir = bundle_dir.resolve()
    resolved_updater = updater_json.resolve()
    errors: list[str] = []

    if not expected_version or not expected_version.strip():
        errors.append("Expected semantic version must not be empty.")

    nsis_files: list[Path] = []
    msi_files: list[Path] = []
    sig_files: list[Path] = []

    if not resolved_dir.is_dir():
        errors.append(f"Bundle directory not found: {resolved_dir}.")
    else:
        nsis_files, msi_files, sig_files = _scan_windows_bundle_dir(resolved_dir)
        for label, ext, files in (
            ("NSIS installer", ".exe", nsis_files),
            ("MSI installer", ".msi", msi_files),
            ("Updater signature", ".sig", sig_files),
        ):
            if not files:
                errors.append(f"No {label} ({ext}) found under {resolved_dir}.")
            else:
                for path in files:
                    if path.stat().st_size <= 0:
                        rel = path.relative_to(resolved_dir)
                        errors.append(f"{label} ({ext}) is empty (0 bytes): {rel}.")

    windows_targets: list[str] = []
    if not resolved_updater.is_file():
        errors.append(f"Updater metadata JSON not found: {resolved_updater}.")
    else:
        try:
            raw_text = resolved_updater.read_text(encoding="utf-8-sig")
            parsed = json.loads(raw_text)
        except (OSError, UnicodeDecodeError, json.JSONDecodeError) as exc:
            errors.append(f"Failed to parse updater metadata JSON ({resolved_updater}): {exc}.")
            parsed = None

        if parsed is not None:
            if not isinstance(parsed, dict):
                errors.append("Updater metadata JSON root must be an object.")
            else:
                actual_version = parsed.get("version")
                if not isinstance(actual_version, str) or not actual_version:
                    errors.append(
                        f"Updater metadata JSON missing non-empty string 'version' "
                        f"(expected '{expected_version}')."
                    )
                elif actual_version != expected_version:
                    errors.append(
                        f"Updater metadata JSON version '{actual_version}' does not match "
                        f"expected version '{expected_version}'."
                    )

                platforms = parsed.get("platforms")
                if not isinstance(platforms, dict) or not platforms:
                    errors.append(
                        "Updater metadata JSON 'platforms' must be a non-empty object "
                        "containing a windows-x86_64 target entry."
                    )
                else:
                    for key in sorted(platforms.keys()):
                        key_lower = str(key).lower()
                        if key_lower.startswith("darwin") or "macos" in key_lower:
                            errors.append(
                                f"Unexpected macOS platform entry '{key}' present in "
                                "updater metadata JSON (Track A macOS must not publish updater entries)."
                            )

                    win_keys = sorted(
                        key
                        for key in platforms.keys()
                        if key == "windows-x86_64" or key.startswith("windows-x86_64-")
                    )
                    if not win_keys:
                        errors.append(
                            "Updater metadata JSON is missing a 'windows-x86_64' platform entry."
                        )
                    else:
                        windows_targets = win_keys
                        for key in win_keys:
                            entry = platforms[key]
                            if not isinstance(entry, dict):
                                errors.append(
                                    f"Updater metadata platform entry '{key}' must be an object."
                                )
                                continue
                            url = entry.get("url")
                            if not isinstance(url, str) or not url.strip():
                                errors.append(
                                    f"Updater metadata platform entry '{key}' has a missing or empty download 'url'."
                                )
                            sig = entry.get("signature")
                            if not isinstance(sig, str) or not sig.strip():
                                errors.append(
                                    f"Updater metadata platform entry '{key}' has a missing or empty 'signature'."
                                )

    if errors:
        print(f"Windows bundle verification failed for {resolved_dir}:", file=sys.stderr)
        for err in errors:
            print(f"  - {err}", file=sys.stderr)
        return 1

    result = {
        "bundle_dir": str(resolved_dir),
        "updater_json": str(resolved_updater),
        "expected_version": expected_version,
        "nsis_files": [str(p) for p in nsis_files],
        "msi_files": [str(p) for p in msi_files],
        "sig_files": [str(p) for p in sig_files],
        "windows_targets": windows_targets,
    }
    if as_json:
        print(json.dumps(result, indent=2))
    else:
        print(f"Windows bundle verification passed: {resolved_dir} (version {expected_version})")
        for path in nsis_files:
            print(f"  ok  .exe: {path.relative_to(resolved_dir)} ({path.stat().st_size} bytes)")
        for path in msi_files:
            print(f"  ok  .msi: {path.relative_to(resolved_dir)} ({path.stat().st_size} bytes)")
        for path in sig_files:
            print(f"  ok  .sig: {path.relative_to(resolved_dir)} ({path.stat().st_size} bytes)")
        print(
            f"  ok  updater JSON: version={expected_version}, "
            f"targets={', '.join(windows_targets)}, no macOS entries"
        )
    return 0


def _sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with open(path, "rb") as fh:
        while True:
            chunk = fh.read(HASH_CHUNK_SIZE)
            if not chunk:
                break
            digest.update(chunk)
    return digest.hexdigest().lower()


def cmd_checksums(
    input_files: list[Path],
    *,
    output_path: Path,
    as_json: bool = False,
) -> int:
    errors: list[str] = []
    seen_names: dict[str, Path] = {}
    resolved_files: list[Path] = []

    for raw_path in input_files:
        resolved = raw_path.resolve()
        if not resolved.exists():
            errors.append(f"Input file not found: {resolved}.")
            continue
        if not resolved.is_file():
            errors.append(f"Input path is not a regular file: {resolved}.")
            continue
        basename = resolved.name
        if basename in seen_names:
            errors.append(
                f"Duplicate basename '{basename}' in checksum inputs "
                f"({seen_names[basename]} and {resolved})."
            )
            continue
        seen_names[basename] = resolved
        resolved_files.append(resolved)

    if not resolved_files and not errors:
        errors.append("At least one input file is required.")

    if errors:
        print("Checksum generation failed:", file=sys.stderr)
        for err in errors:
            print(f"  - {err}", file=sys.stderr)
        return 1

    entries: list[dict[str, str]] = []
    for path in sorted(resolved_files, key=lambda p: p.name):
        entries.append(
            {
                "name": path.name,
                "sha256": _sha256_file(path),
                "path": str(path),
            }
        )

    lines = "".join(f"{entry['sha256']}  {entry['name']}\n" for entry in entries)
    resolved_out = output_path.resolve()
    resolved_out.parent.mkdir(parents=True, exist_ok=True)
    resolved_out.write_bytes(lines.encode("utf-8"))

    result = {
        "output": str(resolved_out),
        "entries": entries,
    }
    if as_json:
        print(json.dumps(result, indent=2))
    else:
        print(f"Wrote SHA-256 checksums to {resolved_out}:")
        for entry in entries:
            print(f"  {entry['sha256']}  {entry['name']}")
    return 0


class _StripAuthOnCrossHostRedirect(urllib.request.HTTPRedirectHandler):
    """Strip Authorization when redirecting to a different host (e.g. GitHub -> Azure Blob)."""

    def redirect_request(self, req, fp, code, msg, headers, newurl):
        new_req = super().redirect_request(req, fp, code, msg, headers, newurl)
        if new_req is not None:
            old_host = urllib.parse.urlparse(req.full_url).netloc.lower()
            new_host = urllib.parse.urlparse(newurl).netloc.lower()
            if old_host != new_host:
                for hdr_dict in (new_req.headers, new_req.unredirected_hdrs):
                    for key in list(hdr_dict.keys()):
                        if key.lower() == "authorization":
                            del hdr_dict[key]
        return new_req


def _github_api_config() -> tuple[str, str, str]:
    api_url = os.environ.get("GITHUB_API_URL", "https://api.github.com").rstrip("/")
    repo = os.environ.get("GITHUB_REPOSITORY", "").strip()
    token = (os.environ.get("GH_TOKEN") or os.environ.get("GITHUB_TOKEN") or "").strip()
    missing = []
    if not repo:
        missing.append("GITHUB_REPOSITORY")
    if not token:
        missing.append("GH_TOKEN / GITHUB_TOKEN")
    if missing:
        raise RuntimeError(f"Missing required environment variable(s): {', '.join(missing)}.")
    return api_url, repo, token


def _github_headers(token: str, accept: str = "application/vnd.github+json") -> dict[str, str]:
    return {
        "Accept": accept,
        "Authorization": f"Bearer {token}",
        "X-GitHub-Api-Version": GITHUB_API_VERSION,
        "User-Agent": USER_AGENT,
    }


def _http_bytes(
    opener: urllib.request.OpenerDirector,
    method: str,
    url: str,
    headers: dict[str, str],
    data: bytes | None = None,
) -> bytes:
    req = urllib.request.Request(url, data=data, headers=headers, method=method)
    try:
        with opener.open(req, timeout=60) as resp:
            return resp.read()
    except urllib.error.HTTPError as exc:
        detail = exc.read().decode("utf-8", errors="replace")
        raise RuntimeError(
            f"GitHub API {method} {url} failed with HTTP {exc.code}: {detail}"
        ) from exc


def _list_release_assets(
    opener: urllib.request.OpenerDirector,
    api_url: str,
    repo: str,
    release_id: str,
    token: str,
) -> list[dict]:
    assets: list[dict] = []
    headers = _github_headers(token)
    for page in range(1, 51):
        raw = _http_bytes(
            opener,
            "GET",
            f"{api_url}/repos/{repo}/releases/{release_id}/assets?per_page=100&page={page}",
            headers,
        )
        items = json.loads(raw.decode("utf-8"))
        if not isinstance(items, list) or not items:
            break
        assets.extend(item for item in items if isinstance(item, dict))
        if len(items) < 100:
            break
    return assets


def cmd_download_release_asset(
    *,
    release_id: str,
    asset_name: str,
    output_path: Path,
) -> int:
    try:
        api_url, repo, token = _github_api_config()
        opener = urllib.request.build_opener(_StripAuthOnCrossHostRedirect())
        assets = _list_release_assets(opener, api_url, repo, release_id, token)
        matches = [a for a in assets if a.get("name") == asset_name]
        if not matches:
            print(
                f"ERROR: Release asset '{asset_name}' not found on release id={release_id}.",
                file=sys.stderr,
            )
            return 1
        asset_url = matches[0].get("url")
        if not isinstance(asset_url, str) or not asset_url:
            print(
                f"ERROR: Release asset '{asset_name}' on release id={release_id} has no API url.",
                file=sys.stderr,
            )
            return 1
        raw = _http_bytes(
            opener,
            "GET",
            asset_url,
            _github_headers(token, accept="application/octet-stream"),
        )
    except RuntimeError as exc:
        print(f"ERROR: {exc}", file=sys.stderr)
        return 1

    resolved_out = output_path.resolve()
    resolved_out.parent.mkdir(parents=True, exist_ok=True)
    resolved_out.write_bytes(raw)
    print(f"Downloaded release asset '{asset_name}' ({len(raw)} bytes) to {resolved_out}")
    return 0


def cmd_upload_release_asset(
    *,
    release_id: str,
    file_path: Path,
    asset_name: str | None = None,
    content_type: str | None = None,
) -> int:
    resolved_file = file_path.resolve()
    if not resolved_file.is_file():
        print(f"ERROR: Upload file not found: {resolved_file}", file=sys.stderr)
        return 1

    target_name = asset_name or resolved_file.name
    effective_ct = content_type or (
        "text/plain; charset=utf-8"
        if target_name.lower().endswith(".txt")
        else "application/octet-stream"
    )
    payload = resolved_file.read_bytes()

    try:
        api_url, repo, token = _github_api_config()
        opener = urllib.request.build_opener(_StripAuthOnCrossHostRedirect())
        rel_raw = _http_bytes(
            opener,
            "GET",
            f"{api_url}/repos/{repo}/releases/{release_id}",
            _github_headers(token),
        )
        release = json.loads(rel_raw.decode("utf-8"))
        upload_url = release.get("upload_url", "")
        if not isinstance(upload_url, str) or not upload_url:
            raise RuntimeError(f"Release id={release_id} response missing upload_url.")

        # Clobber any prior asset with the exact same name on retry without touching others.
        existing = _list_release_assets(opener, api_url, repo, release_id, token)
        for asset in existing:
            if asset.get("name") == target_name and asset.get("id") is not None:
                _http_bytes(
                    opener,
                    "DELETE",
                    f"{api_url}/repos/{repo}/releases/assets/{asset['id']}",
                    _github_headers(token),
                )

        base_upload_url = re.sub(r"\{[^}]*\}$", "", upload_url)
        encoded_name = urllib.parse.quote(target_name, safe="")
        upload_headers = _github_headers(token)
        upload_headers["Content-Type"] = effective_ct
        upload_headers["Content-Length"] = str(len(payload))
        resp_raw = _http_bytes(
            opener,
            "POST",
            f"{base_upload_url}?name={encoded_name}",
            upload_headers,
            data=payload,
        )
        uploaded = json.loads(resp_raw.decode("utf-8"))
    except RuntimeError as exc:
        print(f"ERROR: {exc}", file=sys.stderr)
        return 1

    print(
        f"Uploaded release asset '{target_name}' ({len(payload)} bytes, "
        f"asset_id={uploaded.get('id')}) to release id={release_id}"
    )
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Orion release bundle verification, checksum, and asset transfer CLI."
    )
    sub = parser.add_subparsers(dest="command", required=True)

    p_mac = sub.add_parser(
        "verify-macos",
        help="Verify non-empty .dmg, absence of updater archives/signatures, and strict deep .app code signature.",
    )
    p_mac.add_argument(
        "bundle_dir",
        help="Path to the Tauri release bundle output directory (e.g. src-tauri/target/aarch64-apple-darwin/release/bundle).",
    )
    p_mac.add_argument(
        "--codesign-cmd",
        action="append",
        default=None,
        help=(
            "Override the signature verification command argv (repeatable per token; "
            "the .app bundle path is appended as the final argument). "
            "Defaults to: codesign --verify --deep --strict --verbose=2"
        ),
    )
    p_mac.add_argument(
        "--json",
        action="store_true",
        help="Emit machine-readable JSON verification summary on stdout.",
    )

    p_win = sub.add_parser(
        "verify-windows",
        help="Verify non-empty Windows NSIS/MSI/.sig artifacts and latest.json updater manifest.",
    )
    p_win.add_argument(
        "bundle_dir",
        help="Path to the Tauri Windows release bundle directory (e.g. src-tauri/target/x86_64-pc-windows-msvc/release/bundle).",
    )
    p_win.add_argument(
        "--expected-version",
        required=True,
        help="Expected semantic version string (e.g. 0.6.0 or 0.6.0-rc.1).",
    )
    p_win.add_argument(
        "--updater-json",
        required=True,
        help="Path to the generated/uploaded latest.json updater metadata file.",
    )
    p_win.add_argument(
        "--json",
        action="store_true",
        help="Emit machine-readable JSON verification summary on stdout.",
    )

    p_sums = sub.add_parser(
        "checksums",
        help="Write deterministic lowercase SHA-256 checksums sorted by basename with LF line endings.",
    )
    p_sums.add_argument(
        "--output",
        required=True,
        help="Destination path for the SHA256SUMS file.",
    )
    p_sums.add_argument(
        "files",
        nargs="+",
        help="One or more installer files to hash.",
    )
    p_sums.add_argument(
        "--json",
        action="store_true",
        help="Emit machine-readable JSON checksum summary on stdout.",
    )

    p_dl = sub.add_parser(
        "download-release-asset",
        help="Download a named asset from a GitHub Release ID (works on Draft and Published releases).",
    )
    p_dl.add_argument("--release-id", required=True, help="Target GitHub Release numeric ID.")
    p_dl.add_argument("--name", required=True, help="Exact asset filename to download.")
    p_dl.add_argument("--output", required=True, help="Local path to write the downloaded asset.")

    p_ul = sub.add_parser(
        "upload-release-asset",
        help="Upload a file to a GitHub Release ID, clobbering any prior asset of the same name.",
    )
    p_ul.add_argument("--release-id", required=True, help="Target GitHub Release numeric ID.")
    p_ul.add_argument("--file", required=True, help="Local file path to upload.")
    p_ul.add_argument(
        "--name",
        default=None,
        help="Asset filename on the release (defaults to the local file's basename).",
    )
    p_ul.add_argument(
        "--content-type",
        default=None,
        help="HTTP Content-Type header for the uploaded asset.",
    )
    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)

    if args.command == "verify-macos":
        return cmd_verify_macos(
            Path(args.bundle_dir),
            codesign_cmd=args.codesign_cmd,
            as_json=args.json,
        )
    if args.command == "verify-windows":
        return cmd_verify_windows(
            Path(args.bundle_dir),
            expected_version=args.expected_version,
            updater_json=Path(args.updater_json),
            as_json=args.json,
        )
    if args.command == "checksums":
        return cmd_checksums(
            [Path(p) for p in args.files],
            output_path=Path(args.output),
            as_json=args.json,
        )
    if args.command == "download-release-asset":
        return cmd_download_release_asset(
            release_id=str(args.release_id),
            asset_name=str(args.name),
            output_path=Path(args.output),
        )
    if args.command == "upload-release-asset":
        return cmd_upload_release_asset(
            release_id=str(args.release_id),
            file_path=Path(args.file),
            asset_name=args.name,
            content_type=args.content_type,
        )
    return 1


if __name__ == "__main__":
    sys.exit(main())
