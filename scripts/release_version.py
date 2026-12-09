#!/usr/bin/env python3
"""Orion release version bumper and preflight verification CLI (Module 1).

Zero-dependency, cross-platform Python 3.8+ standard-library tool that serves
as the single source of truth for:
  1. Surgically bumping the semantic version across all five version-bearing
     manifests while preserving formatting, comments, unrelated keys, and
     existing line endings.
  2. Verifying release preflight invariants: strict `v*` semver tag syntax,
     prerelease detection, exact version parity across all five manifests
     (including both package-lock.json root version fields), and
     RELEASE_NOTES.md line-1 exact tag matching.

Usage:
  python scripts/release_version.py bump <X.Y.Z[-prerelease]> [--root <dir>]
  python scripts/release_version.py preflight <vX.Y.Z[-prerelease]> [--root <dir>] [--json] [--github-output <path>]
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from dataclasses import dataclass
from pathlib import Path

# Windows consoles and pipes often aren't UTF-8 and default to CRLF; force UTF-8 + LF.
for _stream in (sys.stdout, sys.stderr):
    try:
        _stream.reconfigure(encoding="utf-8", errors="replace", newline="\n")
    except (AttributeError, ValueError):
        pass

DEFAULT_REPO_ROOT = Path(__file__).resolve().parent.parent

# SemVer 2.0.0 core + optional prerelease (no build metadata; no leading zeros on numeric idents).
SEMVER_RE = re.compile(
    r"^(?P<major>0|[1-9][0-9]*)"
    r"\.(?P<minor>0|[1-9][0-9]*)"
    r"\.(?P<patch>0|[1-9][0-9]*)"
    r"(?:-(?P<prerelease>(?:0|[1-9][0-9]*|[0-9]*[A-Za-z-][0-9A-Za-z-]*)"
    r"(?:\.(?:0|[1-9][0-9]*|[0-9]*[A-Za-z-][0-9A-Za-z-]*))*))?$"
)

TOML_SECTION_RE = re.compile(r"^\s*\[([^\[\]]+)\]\s*(?:#.*)?$")
TOML_ARRAY_TABLE_RE = re.compile(r"^\s*\[\[([^\[\]]+)\]\]\s*(?:#.*)?$")
TOML_NAME_RE = re.compile(r'^(\s*name\s*=\s*)"([^"\r\n]*)"(\s*(?:#.*)?(?:\r\n|\n)?)$')
TOML_VERSION_RE = re.compile(r'^(\s*version\s*=\s*)"([^"\r\n]*)"(\s*(?:#.*)?(?:\r\n|\n)?)$')
TOML_SOURCE_RE = re.compile(r"^\s*source\s*=")


class ReleaseToolError(Exception):
    """Raised on validation, parsing, or I/O errors."""


@dataclass(frozen=True)
class ParsedTag:
    tag: str
    version: str
    prerelease: bool


@dataclass(frozen=True)
class JsonSpan:
    start: int
    end: int
    value: str


@dataclass(frozen=True)
class TomlLineMatch:
    line_index: int
    prefix: str
    value: str
    suffix: str


def validate_bare_semver(version: str) -> tuple[str, bool]:
    """Validate bare semver (`X.Y.Z` or `X.Y.Z-prerelease`) and return (version, prerelease)."""
    if not version:
        raise ReleaseToolError("Invalid version '': version must not be empty.")
    if version[0] in ("v", "V"):
        suggestion = version[1:]
        hint = f" (use '{suggestion}')" if SEMVER_RE.match(suggestion) else ""
        raise ReleaseToolError(
            f"Invalid version '{version}': omit the leading '{version[0]}'{hint}."
        )
    m = SEMVER_RE.match(version)
    if not m:
        raise ReleaseToolError(
            f"Invalid version '{version}': expected semantic version 'X.Y.Z' or 'X.Y.Z-prerelease'."
        )
    return version, m.group("prerelease") is not None


def parse_release_tag(tag: str) -> ParsedTag:
    """Validate strict `v*` semantic version tag (`vX.Y.Z` or `vX.Y.Z-prerelease`)."""
    if not tag or not tag.startswith("v"):
        raise ReleaseToolError(
            f"Invalid release tag '{tag}': expected 'vX.Y.Z' or 'vX.Y.Z-prerelease' with lowercase leading 'v'."
        )
    bare = tag[1:]
    m = SEMVER_RE.match(bare)
    if not m:
        raise ReleaseToolError(
            f"Invalid release tag '{tag}': expected 'vX.Y.Z' or 'vX.Y.Z-prerelease'."
        )
    return ParsedTag(
        tag=f"v{bare}",
        version=bare,
        prerelease=m.group("prerelease") is not None,
    )


def _skip_ws(text: str, idx: int) -> int:
    n = len(text)
    while idx < n and text[idx] in " \t\r\n":
        idx += 1
    return idx


def _find_json_string_spans(
    text: str, target_paths: set[tuple[str, ...]], rel_label: str
) -> dict[tuple[str, ...], JsonSpan]:
    """Locate exact (start, end) spans of string values at specific JSON object paths."""
    decoder = json.JSONDecoder()
    prefixes: set[tuple[str, ...]] = set()
    for path in target_paths:
        for i in range(1, len(path)):
            prefixes.add(path[:i])

    found: dict[tuple[str, ...], JsonSpan] = {}

    def scan_object(idx: int, cur_path: tuple[str, ...]) -> int:
        idx = _skip_ws(text, idx)
        if idx >= len(text) or text[idx] != "{":
            raise ReleaseToolError(f"{rel_label}: expected JSON object at offset {idx}.")
        idx += 1
        while True:
            idx = _skip_ws(text, idx)
            if idx >= len(text):
                raise ReleaseToolError(f"{rel_label}: unexpected end of JSON object.")
            if text[idx] == "}":
                return idx + 1
            if text[idx] != '"':
                raise ReleaseToolError(f"{rel_label}: expected JSON key string at offset {idx}.")
            try:
                key, idx = decoder.raw_decode(text, idx)
            except json.JSONDecodeError as exc:
                raise ReleaseToolError(f"{rel_label}: invalid JSON ({exc}).") from exc
            if not isinstance(key, str):
                raise ReleaseToolError(f"{rel_label}: expected string key in JSON object.")

            idx = _skip_ws(text, idx)
            if idx >= len(text) or text[idx] != ":":
                raise ReleaseToolError(f"{rel_label}: expected ':' after key {key!r}.")
            idx = _skip_ws(text, idx + 1)
            if idx >= len(text):
                raise ReleaseToolError(f"{rel_label}: unexpected end of JSON after key {key!r}.")

            child_path = cur_path + (key,)
            if child_path in prefixes and text[idx] == "{":
                idx = scan_object(idx, child_path)
            else:
                val_start = idx
                try:
                    val, val_end = decoder.raw_decode(text, val_start)
                except json.JSONDecodeError as exc:
                    raise ReleaseToolError(f"{rel_label}: invalid JSON ({exc}).") from exc
                if child_path in target_paths:
                    if not isinstance(val, str):
                        path_str = ".".join(repr(p) for p in child_path)
                        raise ReleaseToolError(
                            f"{rel_label}: expected string at {path_str}, found {type(val).__name__}."
                        )
                    found[child_path] = JsonSpan(start=val_start, end=val_end, value=val)
                idx = val_end

            idx = _skip_ws(text, idx)
            if idx >= len(text):
                raise ReleaseToolError(f"{rel_label}: unexpected end of JSON object.")
            if text[idx] == ",":
                idx += 1
                continue
            if text[idx] == "}":
                return idx + 1
            raise ReleaseToolError(f"{rel_label}: expected ',' or '}}' at offset {idx}.")

    # Validate full JSON document syntax first, then locate exact spans.
    try:
        parsed = json.loads(text)
    except json.JSONDecodeError as exc:
        raise ReleaseToolError(f"{rel_label}: invalid JSON ({exc}).") from exc
    if not isinstance(parsed, dict):
        raise ReleaseToolError(f"{rel_label}: root JSON value must be an object.")

    scan_object(0, ())

    missing = sorted(target_paths - set(found.keys()))
    if missing:
        names = ", ".join(".".join(p or '""' for p in m) for m in missing)
        raise ReleaseToolError(f"{rel_label}: missing required version field(s): {names}.")
    return found


def _apply_json_updates(
    text: str,
    spans: dict[tuple[str, ...], JsonSpan],
    new_version: str,
    rel_label: str,
) -> str:
    replacement = json.dumps(new_version)
    updated = text
    for span in sorted(spans.values(), key=lambda s: s.start, reverse=True):
        updated = updated[: span.start] + replacement + updated[span.end :]

    # Verify the resulting JSON parses cleanly and contains the expected version at every target.
    try:
        parsed = json.loads(updated)
    except json.JSONDecodeError as exc:
        raise ReleaseToolError(f"{rel_label}: surgical update produced invalid JSON ({exc}).") from exc
    for path in spans:
        cur = parsed
        for key in path:
            cur = cur[key]
        if cur != new_version:
            raise ReleaseToolError(f"{rel_label}: post-write verification failed for {path}.")
    return updated


def _read_text_preserving_eol(path: Path, rel_label: str) -> str:
    if not path.is_file():
        raise ReleaseToolError(f"{rel_label}: file not found.")
    try:
        raw = path.read_bytes()
    except OSError as exc:
        raise ReleaseToolError(f"{rel_label}: failed to read file ({exc}).") from exc
    try:
        return raw.decode("utf-8")
    except UnicodeDecodeError as exc:
        raise ReleaseToolError(f"{rel_label}: file is not valid UTF-8 ({exc}).") from exc


def _write_text_preserving_eol(path: Path, text: str, rel_label: str) -> None:
    try:
        path.write_bytes(text.encode("utf-8"))
    except OSError as exc:
        raise ReleaseToolError(f"{rel_label}: failed to write file ({exc}).") from exc


def _parse_cargo_toml(text: str, rel_label: str) -> tuple[str, TomlLineMatch]:
    """Extract `[package].name` and `[package].version` line match from Cargo.toml."""
    lines = text.splitlines(keepends=True)
    section: str | None = None
    pkg_name: str | None = None
    version_matches: list[TomlLineMatch] = []

    for idx, line in enumerate(lines):
        if TOML_ARRAY_TABLE_RE.match(line):
            section = None
            continue
        sec_m = TOML_SECTION_RE.match(line)
        if sec_m:
            section = sec_m.group(1).strip()
            continue
        if section == "package":
            name_m = TOML_NAME_RE.match(line)
            if name_m and pkg_name is None:
                pkg_name = name_m.group(2)
            ver_m = TOML_VERSION_RE.match(line)
            if ver_m:
                version_matches.append(
                    TomlLineMatch(
                        line_index=idx,
                        prefix=ver_m.group(1),
                        value=ver_m.group(2),
                        suffix=ver_m.group(3),
                    )
                )

    if not pkg_name:
        raise ReleaseToolError(f"{rel_label}: missing [package].name.")
    if len(version_matches) != 1:
        raise ReleaseToolError(
            f"{rel_label}: expected exactly 1 [package].version entry, found {len(version_matches)}."
        )
    return pkg_name, version_matches[0]


def _parse_cargo_lock_root_package(
    text: str, package_name: str, rel_label: str
) -> TomlLineMatch:
    """Locate the local root `[[package]]` entry for `package_name` in Cargo.lock."""
    lines = text.splitlines(keepends=True)
    blocks: list[tuple[str | None, TomlLineMatch | None, bool]] = []

    in_pkg = False
    cur_name: str | None = None
    cur_ver: TomlLineMatch | None = None
    cur_has_source = False

    def flush() -> None:
        if in_pkg:
            blocks.append((cur_name, cur_ver, cur_has_source))

    for idx, line in enumerate(lines):
        arr_m = TOML_ARRAY_TABLE_RE.match(line)
        if arr_m:
            flush()
            in_pkg = arr_m.group(1).strip() == "package"
            cur_name = None
            cur_ver = None
            cur_has_source = False
            continue
        if TOML_SECTION_RE.match(line):
            flush()
            in_pkg = False
            cur_name = None
            cur_ver = None
            cur_has_source = False
            continue
        if not in_pkg:
            continue
        name_m = TOML_NAME_RE.match(line)
        if name_m and cur_name is None:
            cur_name = name_m.group(2)
            continue
        ver_m = TOML_VERSION_RE.match(line)
        if ver_m and cur_ver is None:
            cur_ver = TomlLineMatch(
                line_index=idx,
                prefix=ver_m.group(1),
                value=ver_m.group(2),
                suffix=ver_m.group(3),
            )
            continue
        if TOML_SOURCE_RE.match(line):
            cur_has_source = True

    flush()

    local_matches = [
        ver for name, ver, has_source in blocks if name == package_name and not has_source
    ]
    if len(local_matches) != 1 or local_matches[0] is None:
        raise ReleaseToolError(
            f"{rel_label}: expected exactly 1 local [[package]] entry with name = {package_name!r}, "
            f"found {len(local_matches)}."
        )
    return local_matches[0]


def _replace_toml_line(text: str, match: TomlLineMatch, new_version: str) -> str:
    lines = text.splitlines(keepends=True)
    lines[match.line_index] = f'{match.prefix}"{new_version}"{match.suffix}'
    return "".join(lines)


def _check_release_notes(root: Path, expected_tag: str) -> str | None:
    """Validate RELEASE_NOTES.md exists, is non-empty, and has exact `v*` tag on first non-empty line.

    Returns an error string if invalid, or None if valid.
    """
    notes_path = root / "RELEASE_NOTES.md"
    if not notes_path.is_file():
        return "RELEASE_NOTES.md: file not found."
    try:
        content = notes_path.read_text(encoding="utf-8")
    except OSError as exc:
        return f"RELEASE_NOTES.md: failed to read file ({exc})."
    except UnicodeDecodeError as exc:
        return f"RELEASE_NOTES.md: file is not valid UTF-8 ({exc})."

    if content.startswith("\ufeff"):
        content = content[1:]

    first_non_empty: str | None = None
    for line in content.splitlines():
        stripped = line.strip()
        if stripped:
            first_non_empty = stripped
            break

    if first_non_empty is None:
        return "RELEASE_NOTES.md: file is empty."

    # Match exact tag token on line 1 (preventing prefix collisions like v0.6.0 matching v0.6.0-rc.1 or v0.6.01).
    tag_re = re.compile(
        r"(?<![0-9A-Za-z._-])"
        + re.escape(expected_tag)
        + r"(?![0-9A-Za-z_-]|\.[0-9A-Za-z])"
    )
    if not tag_re.search(first_non_empty):
        return (
            f"RELEASE_NOTES.md: first non-empty line must contain exact tag '{expected_tag}' "
            f"(found: {first_non_empty!r})."
        )
    return None


def cmd_bump(root: Path, version_arg: str) -> int:
    new_version, _ = validate_bare_semver(version_arg)

    pkg_path = root / "package.json"
    lock_path = root / "package-lock.json"
    cargo_toml_path = root / "src-tauri" / "Cargo.toml"
    cargo_lock_path = root / "src-tauri" / "Cargo.lock"
    tauri_conf_path = root / "src-tauri" / "tauri.conf.json"

    # Phase 1: Read and validate all five files before writing anything (all-or-nothing).
    pkg_text = _read_text_preserving_eol(pkg_path, "package.json")
    pkg_spans = _find_json_string_spans(pkg_text, {("version",)}, "package.json")
    pkg_updated = _apply_json_updates(pkg_text, pkg_spans, new_version, "package.json")

    lock_text = _read_text_preserving_eol(lock_path, "package-lock.json")
    lock_spans = _find_json_string_spans(
        lock_text,
        {("version",), ("packages", "", "version")},
        "package-lock.json",
    )
    lock_updated = _apply_json_updates(lock_text, lock_spans, new_version, "package-lock.json")

    cargo_toml_text = _read_text_preserving_eol(cargo_toml_path, "src-tauri/Cargo.toml")
    pkg_name, cargo_toml_match = _parse_cargo_toml(cargo_toml_text, "src-tauri/Cargo.toml")
    cargo_toml_updated = _replace_toml_line(cargo_toml_text, cargo_toml_match, new_version)

    cargo_lock_text = _read_text_preserving_eol(cargo_lock_path, "src-tauri/Cargo.lock")
    cargo_lock_match = _parse_cargo_lock_root_package(
        cargo_lock_text, pkg_name, "src-tauri/Cargo.lock"
    )
    cargo_lock_updated = _replace_toml_line(cargo_lock_text, cargo_lock_match, new_version)

    tauri_text = _read_text_preserving_eol(tauri_conf_path, "src-tauri/tauri.conf.json")
    tauri_spans = _find_json_string_spans(
        tauri_text, {("version",)}, "src-tauri/tauri.conf.json"
    )
    tauri_updated = _apply_json_updates(
        tauri_text, tauri_spans, new_version, "src-tauri/tauri.conf.json"
    )

    # Phase 2: Write only files whose content actually changed, preserving exact line endings.
    writes = [
        ("package.json", pkg_path, pkg_spans[("version",)].value, pkg_text, pkg_updated),
        (
            "package-lock.json",
            lock_path,
            f"{lock_spans[('version',)].value} / {lock_spans[('packages', '', 'version')].value}",
            lock_text,
            lock_updated,
        ),
        (
            "src-tauri/Cargo.toml",
            cargo_toml_path,
            cargo_toml_match.value,
            cargo_toml_text,
            cargo_toml_updated,
        ),
        (
            "src-tauri/Cargo.lock",
            cargo_lock_path,
            cargo_lock_match.value,
            cargo_lock_text,
            cargo_lock_updated,
        ),
        (
            "src-tauri/tauri.conf.json",
            tauri_conf_path,
            tauri_spans[("version",)].value,
            tauri_text,
            tauri_updated,
        ),
    ]
    for label, path, old_val, original, content in writes:
        if content == original:
            print(f"Unchanged {label}: {new_version}")
        else:
            _write_text_preserving_eol(path, content, label)
            print(f"Updated {label}: {old_val} -> {new_version}")
    return 0


def cmd_preflight(
    root: Path,
    tag_arg: str,
    *,
    as_json: bool = False,
    github_output: str | None = None,
) -> int:
    parsed = parse_release_tag(tag_arg)
    expected = parsed.version
    errors: list[str] = []
    versions: dict[str, str] = {}

    def record_check(label: str, actual: str) -> None:
        versions[label] = actual
        if actual != expected:
            errors.append(
                f"{label}: version '{actual}' does not match tag '{parsed.tag}' (expected '{expected}')."
            )

    # 1. package.json
    try:
        pkg_text = _read_text_preserving_eol(root / "package.json", "package.json")
        pkg_spans = _find_json_string_spans(pkg_text, {("version",)}, "package.json")
        record_check("package.json", pkg_spans[("version",)].value)
    except ReleaseToolError as exc:
        errors.append(str(exc))

    # 2. package-lock.json (top-level version + root packages[""].version)
    try:
        lock_text = _read_text_preserving_eol(root / "package-lock.json", "package-lock.json")
        lock_spans = _find_json_string_spans(
            lock_text,
            {("version",), ("packages", "", "version")},
            "package-lock.json",
        )
        record_check("package-lock.json (version)", lock_spans[("version",)].value)
        record_check(
            'package-lock.json (packages[""].version)',
            lock_spans[("packages", "", "version")].value,
        )
    except ReleaseToolError as exc:
        errors.append(str(exc))

    # 3. src-tauri/Cargo.toml
    pkg_name = "orion"
    try:
        cargo_toml_text = _read_text_preserving_eol(
            root / "src-tauri" / "Cargo.toml", "src-tauri/Cargo.toml"
        )
        pkg_name, cargo_toml_match = _parse_cargo_toml(cargo_toml_text, "src-tauri/Cargo.toml")
        record_check("src-tauri/Cargo.toml", cargo_toml_match.value)
    except ReleaseToolError as exc:
        errors.append(str(exc))

    # 4. src-tauri/Cargo.lock
    try:
        cargo_lock_text = _read_text_preserving_eol(
            root / "src-tauri" / "Cargo.lock", "src-tauri/Cargo.lock"
        )
        cargo_lock_match = _parse_cargo_lock_root_package(
            cargo_lock_text, pkg_name, "src-tauri/Cargo.lock"
        )
        record_check("src-tauri/Cargo.lock", cargo_lock_match.value)
    except ReleaseToolError as exc:
        errors.append(str(exc))

    # 5. src-tauri/tauri.conf.json
    try:
        tauri_text = _read_text_preserving_eol(
            root / "src-tauri" / "tauri.conf.json", "src-tauri/tauri.conf.json"
        )
        tauri_spans = _find_json_string_spans(
            tauri_text, {("version",)}, "src-tauri/tauri.conf.json"
        )
        record_check("src-tauri/tauri.conf.json", tauri_spans[("version",)].value)
    except ReleaseToolError as exc:
        errors.append(str(exc))

    # 6. RELEASE_NOTES.md
    notes_err = _check_release_notes(root, parsed.tag)
    if notes_err:
        errors.append(notes_err)

    if errors:
        print(f"Preflight failed for tag '{parsed.tag}':", file=sys.stderr)
        for err in errors:
            print(f"  - {err}", file=sys.stderr)
        return 1

    if github_output:
        gh_path = Path(github_output)
        gh_path.parent.mkdir(parents=True, exist_ok=True)
        pre_str = "true" if parsed.prerelease else "false"
        lines = f"tag={parsed.tag}\nversion={parsed.version}\nprerelease={pre_str}\n"
        with open(gh_path, "ab") as fh:
            fh.write(lines.encode("utf-8"))

    result = {
        "tag": parsed.tag,
        "version": parsed.version,
        "prerelease": parsed.prerelease,
        "versions": versions,
    }
    if as_json:
        print(json.dumps(result, indent=2))
    else:
        print(
            f"Preflight passed: tag={parsed.tag} version={parsed.version} "
            f"prerelease={'true' if parsed.prerelease else 'false'}"
        )
        for label, ver in versions.items():
            print(f"  ok  {label}: {ver}")
        print(f"  ok  RELEASE_NOTES.md: line 1 matches {parsed.tag}")
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Orion release version bumper and preflight checker."
    )
    sub = parser.add_subparsers(dest="command", required=True)

    p_bump = sub.add_parser(
        "bump",
        help="Surgically bump the semantic version across all five version-bearing manifests.",
    )
    p_bump.add_argument(
        "version",
        help="Target bare semantic version (X.Y.Z or X.Y.Z-prerelease; no leading 'v').",
    )
    p_bump.add_argument(
        "--root",
        default=str(DEFAULT_REPO_ROOT),
        help="Repository root directory (defaults to the repo containing this script).",
    )

    p_pre = sub.add_parser(
        "preflight",
        help="Validate a v* release tag against all five manifests and RELEASE_NOTES.md.",
    )
    p_pre.add_argument(
        "tag",
        help="Release tag to validate (vX.Y.Z or vX.Y.Z-prerelease).",
    )
    p_pre.add_argument(
        "--root",
        default=str(DEFAULT_REPO_ROOT),
        help="Repository root directory (defaults to the repo containing this script).",
    )
    p_pre.add_argument(
        "--json",
        action="store_true",
        help="Emit machine-readable JSON metadata on stdout.",
    )
    p_pre.add_argument(
        "--github-output",
        default=None,
        help="Append tag, version, and prerelease outputs to a GitHub Actions output file.",
    )
    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    root = Path(args.root).resolve()

    try:
        if args.command == "bump":
            return cmd_bump(root, args.version)
        if args.command == "preflight":
            return cmd_preflight(
                root,
                args.tag,
                as_json=args.json,
                github_output=args.github_output,
            )
    except ReleaseToolError as exc:
        print(f"ERROR: {exc}", file=sys.stderr)
        return 1
    return 1


if __name__ == "__main__":
    sys.exit(main())
