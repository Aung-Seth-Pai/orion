#!/usr/bin/env python3
"""Orion release bundle verification CLI (Module 2).

Zero-dependency, cross-platform Python 3.8+ standard-library tool for verifying
built desktop installer bundles before uploading or publishing them.

Usage:
  python scripts/release_verify.py verify-macos <bundle_dir> [--codesign-cmd <arg> ...] [--json]
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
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


def _resolve_command(cmd: list[str]) -> list[str]:
    if not cmd:
        return cmd
    executable = cmd[0]
    if os.path.sep not in executable and (os.path.altsep is None or os.path.altsep not in executable):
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
        errors.append(f"No .app bundle directory found under {resolved_dir} for signature verification.")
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


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Orion release bundle verification CLI."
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
    return 1


if __name__ == "__main__":
    sys.exit(main())
