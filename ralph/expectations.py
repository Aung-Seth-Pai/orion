#!/usr/bin/env python3
"""Reads docs/expectations.md: what an existing codebase must keep doing.

Usage:
  expectations.py check              validate the file and summarise what's pinned
  expectations.py guard BASE HEAD    check the commits in BASE..HEAD against it (used by ralph/afk.sh)

The file holds markdown tables with at least these columns: ID, Expectation, Decision, Pinned by.
  Decision:  preserve | keep-bug | may-change | fix-bug | remove
  Pinned by: backticked test files (`tests/x.py`, or `tests/x.py::test_name`). Add the word
             planned when the safety-net issues haven't written them yet: the guard protects
             each file from the commit that creates it. Or the word manual: only a human
             can check it, so it goes into every QA plan.

guard fails (exit 1) when a commit in the range:
  - edits docs/expectations.md (only the human changes expectations)
  - deletes, renames, or removes or changes existing lines in a test file pinning a
    preserve or keep-bug expectation (adding new tests to the file is fine)
  - does the same to a file pinning a may-change, fix-bug or remove expectation without
    naming that expectation's ID in its commit message
The expectations are read as they were at BASE, so a run can't loosen its own rules.
"""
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

PATH = "docs/expectations.md"
DECISIONS = {"preserve", "keep-bug", "may-change", "fix-bug", "remove"}
STRICT = {"preserve", "keep-bug"}
ID_RE = re.compile(r"^[A-Z]{1,3}\d+$")
PIN_RE = re.compile(r"`([^`\s]+?)(?:::[^`]+)?`")
CODE_SPAN_RE = re.compile(r"`[^`]*`")


def git(*args):
    p = subprocess.run(
        ["git", "-c", "core.quotepath=false", *args],
        capture_output=True, text=True, encoding="utf-8", errors="replace", check=False,
    )
    return p.returncode, p.stdout


def cells(line):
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


def parse(text):
    """Every row of every table that has ID, Decision and Pinned by columns."""
    rows, header = [], None
    for n, line in enumerate(text.splitlines(), 1):
        if not line.strip().startswith("|"):
            header = None
            continue
        c = cells(line)
        if header is None:
            low = [h.lower() for h in c]
            if "id" in low and "decision" in low and "pinned by" in low:
                header = low
            continue
        if all(re.fullmatch(r":?-+:?", x) for x in c if x):
            continue
        row = dict(zip(header, c))
        pins_text = row.get("pinned by", "")
        pins = sorted({p.replace("\\", "/") for p in PIN_RE.findall(pins_text)})
        outside_code = CODE_SPAN_RE.sub(" ", pins_text).lower()
        rows.append({
            "line": n,
            "id": row.get("id", ""),
            "expectation": row.get("expectation", ""),
            "decision": row.get("decision", "").lower().strip("`* "),
            "pins": pins,
            "pins_outside_code": outside_code,
        })
    return rows


def check():
    rc, root = git("rev-parse", "--show-toplevel")
    if rc == 0:
        os.chdir(root.strip())
    if not os.path.exists(PATH):
        sys.exit(f"{PATH} not found")
    with open(PATH, encoding="utf-8") as fh:
        rows = parse(fh.read())
    errors, seen = [], set()
    if not rows:
        errors.append("no expectation tables found (need columns: ID, Expectation, Decision, Pinned by)")
    by_decision, planned, manual, pinned = {}, [], [], []
    for r in rows:
        where = f"line {r['line']} ({r['id'] or 'no id'})"
        if not ID_RE.match(r["id"]):
            errors.append(f"{where}: ID should look like E1 or N1")
        elif r["id"] in seen:
            errors.append(f"{where}: duplicate ID")
        seen.add(r["id"])
        if r["decision"] not in DECISIONS:
            errors.append(f"{where}: decision '{r['decision']}' isn't one of {', '.join(sorted(DECISIONS))}")
        by_decision.setdefault(r["decision"], []).append(r["id"])
        missing = [p for p in r["pins"] if not os.path.exists(p)]
        is_planned = re.search(r"\bplanned\b", r["pins_outside_code"]) is not None
        is_manual = re.search(r"\bmanual\b", r["pins_outside_code"]) is not None
        if r["pins"] and not missing:
            pinned.append(r["id"])
        elif r["pins"] and is_planned:
            planned.append(f"{r['id']} ({', '.join(missing)})")
        elif r["pins"]:
            errors.append(f"{where}: pinned test file `{missing[0]}` doesn't exist (write it, or mark it planned)")
        elif is_planned:
            errors.append(f"{where}: 'planned' needs the test file it will be, e.g. `tests/characterization/test_x.py` (planned)")
        elif is_manual:
            manual.append(r["id"])
        elif r["decision"] in STRICT:
            errors.append(f"{where}: a {r['decision']} expectation needs a pinning test file, planned or not, or 'manual'")
    print(f"{len(rows)} expectations: " + ", ".join(f"{k} {len(v)}" for k, v in sorted(by_decision.items())))
    print(f"pinned by tests: {len(pinned)}  |  planned (safety-net issues needed): {', '.join(planned) or 'none'}"
          f"  |  manual (QA plan only): {', '.join(manual) or 'none'}")
    for e in errors:
        print(f"ERROR {e}")
    sys.exit(1 if errors else 0)


def guard(base, head):
    rc, text = git("show", f"{base}:{PATH}")
    if rc != 0:
        return 0  # no expectations at the start of the run: nothing to guard
    rows = parse(text)
    pinned_by = {}
    for r in rows:
        for p in r["pins"]:
            pinned_by.setdefault(p, []).append(r)
    _, commits = git("rev-list", "--reverse", f"{base}..{head}")
    violations = []
    for c in commits.split():
        _, subject = git("log", "-1", "--format=%s", c)
        _, message = git("log", "-1", "--format=%B", c)
        label = f"{c[:9]} '{subject.strip()}'"
        _, status = git("diff-tree", "--root", "-m", "-r", "--no-commit-id", "--name-status", "-M", c)
        _, numstat = git("diff-tree", "--root", "-m", "-r", "--no-commit-id", "--numstat", "-M", c)
        deleted_lines = {}
        for line in numstat.splitlines():
            parts = line.split("\t")
            if len(parts) == 3 and parts[1].isdigit():
                deleted_lines[parts[2]] = deleted_lines.get(parts[2], 0) + int(parts[1])
        destructive = set()
        edited_expectations = False
        for line in status.splitlines():
            parts = line.split("\t")
            kind, paths = parts[0], parts[1:]
            if PATH in paths:
                edited_expectations = True
            if kind.startswith("R"):
                destructive.update(paths)
            elif kind.startswith("D"):
                destructive.add(paths[0])
            elif kind.startswith("M") and deleted_lines.get(paths[0], 0) > 0:
                destructive.add(paths[0])
        if edited_expectations:
            violations.append(f"{label} edits {PATH}; only the human changes expectations")
        for f in sorted(destructive):
            for r in pinned_by.get(f, []):
                if r["decision"] in STRICT:
                    violations.append(f"{label} changes or removes existing lines in `{f}`, which pins "
                                      f"{r['id']} ({r['decision']}): {r['expectation'][:80]}")
                elif not re.search(rf"\b{re.escape(r['id'])}\b", message):
                    violations.append(f"{label} changes `{f}`, which pins {r['id']} ({r['decision']}), "
                                      f"but the commit message doesn't name {r['id']}")
    for v in violations:
        print(f"Expectation guard: {v}")
    return 1 if violations else 0


def main():
    if len(sys.argv) >= 2 and sys.argv[1] == "guard" and len(sys.argv) == 4:
        sys.exit(guard(sys.argv[2], sys.argv[3]))
    if len(sys.argv) == 1 or (len(sys.argv) == 2 and sys.argv[1] == "check"):
        check()
    print(__doc__)
    sys.exit(2)


if __name__ == "__main__":
    main()
