#!/usr/bin/env python3
"""Collects the facts a QA review is built on, so the map and plan rest on evidence.

Usage:
  qa_context.py [--since SHA] [--json]

Range: --since SHA if given; otherwise the commit recorded in docs/system-map.md
("Map of commit: <sha>"); otherwise the whole history (first review).

Prints: the range, commits in it, files changed, issues finished in it, open
compromises, COMPROMISE( markers in code, and an inventory of every test by file.
"""
import argparse
import json
import os
import re
import subprocess
import sys

# Windows consoles and pipes often aren't UTF-8 and default to CRLF; force UTF-8 + LF.
for _stream in (sys.stdout, sys.stderr):
    try:
        _stream.reconfigure(encoding="utf-8", errors="replace", newline="\n")
    except (AttributeError, ValueError):
        pass

TEST_PATH = re.compile(
    r"(^|/)(tests?|specs?|__tests__|testing)/|(^|/)test_[^/]*\.py$|_test\.(py|go|exs|rs)$"
    r"|\.(test|spec)\.[cm]?[jt]sx?$|_spec\.rb$|Tests?\.(java|kt|cs)$"
)
SOURCE_EXT = {".py", ".js", ".jsx", ".ts", ".tsx", ".mjs", ".cjs", ".go", ".rs", ".rb", ".java", ".kt",
              ".cs", ".ex", ".exs", ".php", ".swift", ".scala", ".sql", ".sh", ".vue", ".svelte"}
SKIP_PREFIXES = ("ralph/", "scripts/", "issues/", "docs/", "qa/", ".github/", ".agents/", ".gemini/", ".claude/")

# Test-name extractors, by file extension. Each returns names as they'd be cited: file::name
NAME_PATTERNS = {
    ".py": [re.compile(r"^\s*(?:async\s+)?def\s+(test\w*)\s*\(", re.MULTILINE)],
    ".go": [re.compile(r"^func\s+(Test\w+)\s*\(", re.MULTILINE)],
    ".rs": [re.compile(r"#\[(?:tokio::)?test\][^\n]*\n\s*(?:pub\s+)?(?:async\s+)?fn\s+(\w+)")],
    ".rb": [re.compile(r"^\s*it\s+(['\"])(.+?)\1", re.MULTILINE)],
    ".exs": [re.compile(r"^\s*test\s+\"(.+?)\"", re.MULTILINE)],
    ".java": [re.compile(r"@Test[^\n]*\n(?:\s*@[^\n]*\n)*\s*(?:public\s+|protected\s+|private\s+)?void\s+(\w+)\s*\(")],
    ".kt": [re.compile(r"@Test[^\n]*\n(?:\s*@[^\n]*\n)*\s*fun\s+`?([^`(]+)`?\s*\(")],
    ".cs": [re.compile(r"\[(?:Fact|Theory|Test|TestMethod)[^\]]*\][^\n]*\n(?:\s*\[[^\n]*\n)*\s*public\s+(?:async\s+)?[\w<>]+\s+(\w+)\s*\(")],
}
JS_PATTERN = re.compile(r"\b(?:it|test)(?:\.(?:only|skip|concurrent|each\([^)]*\)))?\(\s*(['\"`])(.+?)\1")


def git(*args, check=True):
    p = subprocess.run(
        ["git", "-c", "core.quotepath=false", *args],
        capture_output=True, text=True, encoding="utf-8", errors="replace", check=False,
    )
    if check and p.returncode != 0:
        raise RuntimeError(p.stderr.strip())
    return p.stdout


def split_cells(line):
    """Split a markdown table row into cells, ignoring pipes inside backticks or escaped as \\|."""
    s = line.strip()
    if s.startswith("|"):
        s = s[1:]
    if s.endswith("|") and not s.endswith("\\|"):
        s = s[:-1]
    out, buf, in_code, i = [], [], False, 0
    while i < len(s):
        ch = s[i]
        if ch == "\\" and i + 1 < len(s) and s[i + 1] == "|" and not in_code:
            buf.append("|")
            i += 2
            continue
        if ch == "`":
            in_code = not in_code
            buf.append(ch)
        elif ch == "|" and not in_code:
            out.append("".join(buf).strip())
            buf = []
        else:
            buf.append(ch)
        i += 1
    out.append("".join(buf).strip())
    return out


def test_names(path):
    ext = os.path.splitext(path)[1]
    try:
        with open(path, encoding="utf-8", errors="replace") as fh:
            text = fh.read()
    except OSError:
        return []
    if ext in (".js", ".jsx", ".ts", ".tsx", ".mjs", ".cjs"):
        return [m.group(2) for m in JS_PATTERN.finditer(text)]
    names = []
    for pat in NAME_PATTERNS.get(ext, []):
        for m in pat.finditer(text):
            names.append(m.group(m.lastindex))
    return names


def test_inventory(files):
    inv = {}
    for f in files:
        if TEST_PATH.search(f) and os.path.splitext(f)[1] in SOURCE_EXT | {".exs"}:
            inv[f] = test_names(f)
    return inv


def map_commit(root):
    p = os.path.join(root, "docs", "system-map.md")
    if os.path.exists(p):
        with open(p, encoding="utf-8") as fh:
            m = re.search(r"Map of commit:\s*`?([0-9a-f]{7,40})", fh.read())
        if m:
            return m.group(1)
    return None


def open_compromises(root):
    p = os.path.join(root, "issues", "compromises.md")
    if not os.path.exists(p):
        return []
    rows = []
    with open(p, encoding="utf-8") as fh:
        lines = fh.readlines()
    for line in lines:
        if line.lstrip().startswith("|") and not re.match(r"^\s*\|\s*:?-", line):
            cells = split_cells(line)
            if len(cells) >= 8 and cells[0].lower() != "kind" and cells[-1].lower() not in ("resolved", "accepted"):
                rows.append({"kind": cells[0], "interim": cells[1], "intended": cells[2], "where": cells[3],
                             "resolved_by": cells[6], "status": cells[-1]})
    return rows


def collect(since=None):
    root = git("rev-parse", "--show-toplevel").strip()
    os.chdir(root)
    head = git("rev-parse", "HEAD").strip()
    base = since or map_commit(root)
    if base:
        try:
            base = git("rev-parse", "--verify", f"{base}^{{commit}}").strip()
        except RuntimeError as exc:
            source = "--since" if since else "docs/system-map.md"
            raise RuntimeError(
                f"commit '{base}' from {source} does not exist in this repo (rebased or amended?); "
                f"pass --since <sha> explicitly. ({exc})"
            ) from exc
        rng = f"{base}..{head}"
        commits = git("log", "--format=%h %ad %s", "--date=short", rng).splitlines()
        changed = [l.split("\t") for l in git("diff", "--name-status", base, head).splitlines() if l]
        finished = [f for f in git("diff", "--name-only", "--diff-filter=A", base, head, "--", "issues/done/").splitlines() if f]
    else:
        commits = git("log", "--format=%h %ad %s", "--date=short").splitlines()
        changed = [["A", f] for f in git("ls-files").splitlines()]
        finished = [f for f in git("ls-files", "issues/done/").splitlines() if f]
    tracked = git("ls-files").splitlines()
    markers = [l for l in git("grep", "-n", "COMPROMISE(", "--", ".", ":!issues", ":!ralph", ":!docs", ":!qa",
                              check=False).splitlines() if l]
    source_changed = [c for c in changed if os.path.splitext(c[-1])[1] in SOURCE_EXT
                      and not c[-1].startswith(SKIP_PREFIXES) and not TEST_PATH.search(c[-1])]
    tests_changed = [c for c in changed if TEST_PATH.search(c[-1])]
    return {
        "root": root, "head": head, "base": base, "first_review": base is None,
        "commits": commits, "source_changed": source_changed, "tests_changed": tests_changed,
        "other_changed": [c for c in changed if c not in source_changed and c not in tests_changed],
        "issues_finished": finished, "open_compromises": open_compromises(root), "compromise_markers": markers,
        "tests": test_inventory(tracked),
        "source_files": [f for f in tracked if os.path.splitext(f)[1] in SOURCE_EXT
                         and not f.startswith(SKIP_PREFIXES) and not TEST_PATH.search(f)],
    }


def render(c):
    out = ["# QA context", ""]
    out.append(f"Head: `{c['head'][:12]}`")
    out.append("Range: whole history (first review: no map yet)" if c["first_review"]
               else f"Range: `{c['base'][:12]}..{c['head'][:12]}` (since the last map)")
    out.append("")
    out.append(f"## Commits ({len(c['commits'])})")
    out += [f"- {l}" for l in c["commits"][:60]] or ["- none"]
    if len(c["commits"]) > 60:
        out.append(f"- ... and {len(c['commits']) - 60} more")
    for title, key in (("Source files changed", "source_changed"), ("Test files changed", "tests_changed")):
        out.append("")
        out.append(f"## {title} ({len(c[key])})")
        out += [f"- {s} `{f}`" for s, *_, f in c[key]] or ["- none"]
    out.append("")
    out.append(f"## Issues finished in range ({len(c['issues_finished'])})")
    out += [f"- {f}" for f in c["issues_finished"]] or ["- none"]
    out.append("")
    out.append(f"## Open compromises ({len(c['open_compromises'])})")
    out += [f"- [{r['kind']}] {r['interim']} → {r['intended']} ({r['where']}; resolved by {r['resolved_by']}; {r['status']})"
            for r in c["open_compromises"]] or ["- none"]
    out.append("")
    out.append(f"## COMPROMISE markers in code ({len(c['compromise_markers'])})")
    out += [f"- `{m}`" for m in c["compromise_markers"]] or ["- none"]
    out.append("")
    total = sum(len(v) for v in c["tests"].values())
    out.append(f"## Test inventory ({total} tests in {len(c['tests'])} files). Cite as `file::name`")
    for f, names in sorted(c["tests"].items()):
        out.append(f"- `{f}` ({len(names)})")
        out += [f"  - {n}" for n in names]
    out.append("")
    out.append(f"## Source files ({len(c['source_files'])})")
    out += [f"- `{f}`" for f in c["source_files"]]
    return "\n".join(out)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--since", help="review range start (commit); default: the map's commit")
    ap.add_argument("--json", action="store_true")
    a = ap.parse_args()
    try:
        c = collect(a.since)
    except RuntimeError as e:
        sys.exit(f"git failed: {e}")
    print(json.dumps(c, indent=2) if a.json else render(c))


if __name__ == "__main__":
    main()
