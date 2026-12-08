#!/usr/bin/env python3
"""Checks docs/system-map.md against the code, so the map can't quietly drift or invent things.

Usage:
  check_map.py [--map docs/system-map.md]

Errors (exit 1):
  - no "Map of commit: <sha>" line, or that commit isn't in this branch's history
  - a cited test (`path::name`) whose file or test name doesn't exist
  - a contract bullet that neither cites a test nor says "unverified"
  - a module card listing a file or folder that doesn't exist
Warnings:
  - source files no module card covers
  - cards whose files changed after the map's commit (stale)
  - cards longer than about a screen
"""
import argparse
import os
import re
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from qa_context import SKIP_PREFIXES, SOURCE_EXT, TEST_PATH, test_inventory

# Windows consoles and pipes often aren't UTF-8 and default to CRLF; force UTF-8 + LF.
for _stream in (sys.stdout, sys.stderr):
    try:
        _stream.reconfigure(encoding="utf-8", errors="replace", newline="\n")
    except (AttributeError, ValueError):
        pass

CITE = re.compile(r"`([^`\s]+?)::([^`]+?)`")
PATH = re.compile(r"`([\w./+@\[\]-]+(?:/|\.\w+))`")
FILE_EXT_RE = re.compile(r"\.[A-Za-z0-9]+$")
MAX_CARD_LINES = 35


def git(*args):
    p = subprocess.run(
        ["git", "-c", "core.quotepath=false", *args],
        capture_output=True, text=True, encoding="utf-8", errors="replace", check=False,
    )
    return p.returncode, p.stdout.strip()


def looks_like_test_file(path):
    """Distinguish test citations (`tests/x.rs::foo`) from code tokens (`std::io::Error`, `Foo::new`)."""
    return "/" in path or "\\" in path or FILE_EXT_RE.search(path) is not None


def find_citations(text):
    out = []
    for path, name in CITE.findall(text):
        if looks_like_test_file(path):
            out.append((path.replace("\\", "/"), name))
    return out


def cards(text):
    """Module cards: '### ' headings inside the '## Modules' section."""
    m = re.search(r"^##\s+Modules\s*$(.*?)(?=^##\s|\Z)", text, re.MULTILINE | re.DOTALL)
    if not m:
        return None
    parts = re.split(r"^###\s+", m.group(1), flags=re.MULTILINE)[1:]
    out = []
    for p in parts:
        title, _, body = p.partition("\n")
        out.append((title.strip(), body))
    return out


def contract_bullets(body):
    lines = body.splitlines()
    inside, bullets = False, []
    for line in lines:
        s = line.strip()
        if s.startswith("**Contract"):
            inside = True
            continue
        if inside and s.startswith("**"):
            break
        if inside and s.startswith(("- ", "* ")):
            bullets.append(s)
    return bullets


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--map", default="docs/system-map.md")
    a = ap.parse_args()
    rc, root = git("rev-parse", "--show-toplevel")
    if rc:
        sys.exit("not inside a git repo")
    os.chdir(root)
    if not os.path.exists(a.map):
        sys.exit(f"{a.map} not found")
    with open(a.map, encoding="utf-8") as fh:
        text = fh.read()
    errors, warnings = [], []

    m = re.search(r"Map of commit:\s*`?([0-9a-f]{7,40})", text)
    sha = None
    if not m:
        errors.append('no "Map of commit: <sha>" line')
    elif git("merge-base", "--is-ancestor", m.group(1), "HEAD")[0] != 0:
        errors.append(f"map commit {m.group(1)} is not in this branch's history")
    else:
        sha = m.group(1)

    _, files = git("ls-files")
    tracked = set(files.splitlines())
    inventory = test_inventory(sorted(tracked))
    changed = set(git("diff", "--name-only", sha, "HEAD")[1].splitlines()) if sha else set()

    for path, name in find_citations(text):
        base = re.sub(r"\[.*\]$", "", name).strip()
        short_base = re.sub(r"\[.*\]$", "", name.split("::")[-1]).strip()
        tests_in_file = inventory.get(path, [])
        if path not in tracked:
            errors.append(f"cited test file doesn't exist: `{path}::{name}`")
        elif base not in tests_in_file and short_base not in tests_in_file:
            errors.append(f"cited test not found in {path}: `{name}`")

    cs = cards(text)
    if cs is None:
        errors.append('no "## Modules" section with "### <module>" cards')
        cs = []
    covered = []
    report = []
    for title, body in cs:
        name = title.split(":")[0].strip()
        n_lines = len([l for l in body.splitlines() if l.strip()])
        bullets = contract_bullets(body)
        if not bullets:
            errors.append(f"card '{name}': no **Contract** bullets")
        uncited = [b for b in bullets if not find_citations(b) and "unverified" not in b.lower()]
        for b in uncited:
            errors.append(f"card '{name}': contract claim cites no test and isn't marked unverified: {b[:90]}")
        unverified = sum(1 for b in bullets if "unverified" in b.lower())
        files_line = next((l for l in body.splitlines() if l.strip().startswith("**Files")), "")
        paths = [p.replace("\\", "/") for p in PATH.findall(files_line)]
        if not paths:
            errors.append(f"card '{name}': no **Files:** line with backticked paths")
        for p in paths:
            if p.endswith("/"):
                if not any(t.startswith(p) for t in tracked):
                    errors.append(f"card '{name}': folder `{p}` has no tracked files")
            elif p not in tracked:
                errors.append(f"card '{name}': file `{p}` doesn't exist")
        covered += paths
        stale = sorted(f for f in changed if any(f == p or (p.endswith("/") and f.startswith(p)) for p in paths))
        if stale:
            warnings.append(f"card '{name}' is stale: changed since the map's commit: " + ", ".join(stale))
        if n_lines > MAX_CARD_LINES:
            warnings.append(f"card '{name}' is {n_lines} lines; keep cards to about a screen")
        report.append(f"  {name}: {len(bullets)} contract claims, {unverified} unverified")

    sources = [f for f in tracked if os.path.splitext(f)[1] in SOURCE_EXT
               and not f.startswith(SKIP_PREFIXES) and not TEST_PATH.search(f)
               and os.path.isfile(f) and os.path.getsize(f) > 0]
    unmapped = [f for f in sources if not any(f == p or (p.endswith("/") and f.startswith(p)) for p in covered)]
    if unmapped:
        warnings.append("source files no card covers: " + ", ".join(unmapped))

    print(f"Map: {a.map}  commit: {sha or '?'}  modules: {len(cs)}")
    print("\n".join(report))
    for e in errors:
        print(f"ERROR {e}")
    for w in warnings:
        print(f"warn  {w}")
    if not errors and not warnings:
        print("map is consistent with the code")
    sys.exit(1 if errors else 0)


if __name__ == "__main__":
    main()
