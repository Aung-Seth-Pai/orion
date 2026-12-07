#!/usr/bin/env python3
"""Status of the local issue files written by prd-to-issues.

Reads issues/NNN-*.md (open) and issues/done/NNN-*.md (finished) and works out
which open issues an AFK agent may pick up right now.

Usage:
  issues_status.py              human-readable summary (also inlined into the Ralph context)
  issues_status.py --signal     one word: READY, DONE or NEEDS_HUMAN
  issues_status.py --lint       problems in the issue files; exit 1 if there are errors
  issues_status.py --json       everything, as JSON
  issues_status.py --next-number  next free issue number across issues/ and issues/done/

Blockers are matched by issue number, not path, because finished issues move to done/.
"""
import argparse
import json
import os
import re
import subprocess
import sys

# Windows consoles and pipes often aren't UTF-8 and default to CRLF; force UTF-8 + LF
# so bash command substitutions never capture a trailing '\r'.
for _stream in (sys.stdout, sys.stderr):
    try:
        _stream.reconfigure(encoding="utf-8", errors="replace", newline="\n")
    except (AttributeError, ValueError):
        pass

NUM_FILE = re.compile(r"^(\d{3,})-.+\.md$")
BLOCKER_REF = re.compile(r"(?<![\d])(\d{3,})-[\w.-]*?\.md")
FIELD_START = re.compile(r"^\s*[-*]\s+\*\*")


def repo_root():
    try:
        out = subprocess.run(["git", "rev-parse", "--show-toplevel"],
                             capture_output=True, text=True, encoding="utf-8", errors="replace", check=True)
        return out.stdout.strip()
    except (OSError, subprocess.CalledProcessError):
        return os.getcwd()


def list_numbered(dirpath):
    found = []
    if not os.path.isdir(dirpath):
        return found
    for name in sorted(os.listdir(dirpath)):
        m = NUM_FILE.match(name)
        if m and os.path.isfile(os.path.join(dirpath, name)):
            found.append((int(m.group(1)), m.group(1), name))
    return found


def field_block(lines, label):
    """Text of a '- **Label:** ...' field, including continuation lines."""
    for i, line in enumerate(lines):
        if f"**{label}:**" in line:
            chunk = [line.split(f"**{label}:**", 1)[1]]
            for nxt in lines[i + 1:]:
                if not nxt.strip() or nxt.lstrip().startswith("#") or FIELD_START.match(nxt):
                    break
                chunk.append(nxt)
            return "\n".join(chunk)
    return None


def parse_issue(path, name, num):
    with open(path, encoding="utf-8", errors="replace") as f:
        text = f.read()
    lines = text.splitlines()
    title = next((l.lstrip("# ").strip() for l in lines if l.startswith("# ")), name)
    title = re.sub(r"^\d{3,}\s*[:.-]\s*", "", title)

    type_text = field_block(lines, "Type")
    if type_text is None:
        itype = None
    else:
        has_afk = re.search(r"\bAFK\b", type_text) is not None
        has_hitl = re.search(r"\bHITL\b", type_text) is not None
        itype = "AFK" if has_afk and not has_hitl else "HITL" if has_hitl and not has_afk else "AMBIGUOUS"

    blocked_text = field_block(lines, "Blocked by")
    blockers = sorted({int(n) for n in BLOCKER_REF.findall(blocked_text or "")})

    ac = re.search(r"^##\s+Acceptance criteria\s*$(.*?)(?=^##\s|\Z)", text, re.MULTILINE | re.DOTALL)
    ac_body = ac.group(1) if ac else ""
    unchecked = len(re.findall(r"^\s*[-*]\s+\[ \]", ac_body, re.MULTILINE))
    checked = len(re.findall(r"^\s*[-*]\s+\[[xX]\]", ac_body, re.MULTILINE))

    return {
        "number": num,
        "file": name,
        "title": title,
        "type": itype,
        "blocked_by": blockers,
        "blocked_by_field_found": blocked_text is not None,
        "blocked_by_raw": (blocked_text or "").strip(),
        "in_progress": re.search(r"^##\s+Progress notes", text, re.MULTILINE) is not None,
        "acceptance": {"done": checked, "open": unchecked, "section_found": ac is not None},
    }


def analyse(root):
    issues_dir = os.path.join(root, "issues")
    done_dir = os.path.join(issues_dir, "done")
    open_files = list_numbered(issues_dir)
    done_files = list_numbered(done_dir)
    done_by_num = {}
    errors, warnings = [], []
    for n, _, name in done_files:
        if n in done_by_num:
            errors.append(f"two finished issues in issues/done/ share number {n:03d}: {done_by_num[n]} and {name}")
        done_by_num[n] = name
    done_nums = set(done_by_num)

    issues = [parse_issue(os.path.join(issues_dir, name), name, n) for n, _, name in open_files]
    by_num = {}
    for it in issues:
        if it["number"] in by_num:
            errors.append(f"two open issues share number {it['number']:03d}: {by_num[it['number']]['file']} and {it['file']}")
        by_num[it["number"]] = it
        if it["number"] in done_nums:
            errors.append(f"{it['file']}: number {it['number']:03d} also exists in issues/done/")
    known = set(by_num) | done_nums

    for it in issues:
        f = it["file"]
        if it["type"] is None:
            errors.append(f"{f}: no '**Type:**' field, so the loop will never pick it up")
        elif it["type"] == "AMBIGUOUS":
            errors.append(f"{f}: Type must be exactly one of AFK or HITL (looks like the template placeholder)")
        if not it["blocked_by_field_found"]:
            warnings.append(f"{f}: no '**Blocked by:**' field; treating it as unblocked")
        elif not it["blocked_by"] and re.search(r"\b\d{3,}\b", it["blocked_by_raw"]) and not re.match(r"(?i)^none\b", it["blocked_by_raw"]):
            warnings.append(f"{f}: '**Blocked by:**' mentions issue numbers ({it['blocked_by_raw'][:60]}) without '.md' filenames; treating it as unblocked")
        for b in it["blocked_by"]:
            if b == it["number"]:
                errors.append(f"{f}: blocks itself")
            elif b not in known:
                errors.append(f"{f}: blocked by {b:03d}, which doesn't exist in issues/ or issues/done/")
        if not it["acceptance"]["section_found"]:
            warnings.append(f"{f}: no '## Acceptance criteria' section; an agent can't tell when it's done")
        elif it["acceptance"]["open"] + it["acceptance"]["done"] == 0:
            warnings.append(f"{f}: acceptance criteria have no checkboxes")

    # cycles among open issues
    state = {}

    def visit(n, stack):
        state[n] = 1
        for b in by_num[n]["blocked_by"]:
            if b in by_num:
                if state.get(b) == 1:
                    cyc = [*stack[stack.index(b):], b] if b in stack else [n, b]
                    errors.append("dependency cycle: " + " -> ".join(f"{x:03d}" for x in cyc))
                elif state.get(b) is None:
                    visit(b, [*stack, b])
        state[n] = 2

    for n in by_num:
        if state.get(n) is None:
            visit(n, [n])

    eligible, blocked, hitl, invalid = [], [], [], []
    for it in issues:
        open_blockers = [b for b in it["blocked_by"] if b not in done_nums]
        it["waiting_on"] = open_blockers
        if it["type"] not in ("AFK", "HITL"):
            invalid.append(it)
        elif it["type"] == "HITL":
            hitl.append(it)
        elif open_blockers:
            blocked.append(it)
        else:
            eligible.append(it)

    if not issues:
        signal = "DONE"
    elif eligible:
        signal = "READY"
    else:
        signal = "NEEDS_HUMAN"

    all_nums = [n for n, _, _ in open_files] + [n for n, _, _ in done_files]
    return {
        "signal": signal,
        "eligible": eligible,
        "blocked": blocked,
        "hitl": hitl,
        "invalid": invalid,
        "done": [name for _, _, name in done_files],
        "errors": errors,
        "warnings": warnings,
        "next_number": (max(all_nums) + 1) if all_nums else 1,
    }


def fmt(it):
    extra = []
    if it.get("in_progress"):
        extra.append("in progress")
    a = it["acceptance"]
    if a["open"] + a["done"]:
        extra.append(f"{a['done']}/{a['open'] + a['done']} criteria")
    return f"{it['number']:03d} {it['title']}" + (f" ({', '.join(extra)})" if extra else "")


def summary(r):
    out = [f"Signal: {r['signal']}"]
    out.append(f"Eligible now (AFK, all blockers done): {len(r['eligible'])}")
    out += [f"  - {fmt(it)}" for it in r["eligible"]]
    if r["blocked"]:
        out.append(f"Blocked AFK: {len(r['blocked'])}")
        hitl_nums = {it["number"] for it in r["hitl"]}
        out += [f"  - {fmt(it)}  waiting on " + ", ".join(
            f"{b:03d}" + (" (HITL)" if b in hitl_nums else "") for b in it["waiting_on"]) for it in r["blocked"]]
    if r["hitl"]:
        out.append(f"HITL (needs a human, never picked by the loop): {len(r['hitl'])}")
        out += [f"  - {fmt(it)}" for it in r["hitl"]]
    if r["invalid"]:
        out.append(f"Unreadable Type (never picked): {len(r['invalid'])}")
        out += [f"  - {it['file']}" for it in r["invalid"]]
    out.append(f"Done: {len(r['done'])}")
    out.append(f"Next free issue number: {r['next_number']:03d}")
    if r["errors"] or r["warnings"]:
        out.append("Problems:")
        out += [f"  ERROR {e}" for e in r["errors"]]
        out += [f"  warn  {w}" for w in r["warnings"]]
    return "\n".join(out)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    g = ap.add_mutually_exclusive_group()
    g.add_argument("--signal", action="store_true")
    g.add_argument("--lint", action="store_true")
    g.add_argument("--json", action="store_true")
    g.add_argument("--next-number", action="store_true")
    ap.add_argument("--root", default=None, help="repo root (default: git toplevel or cwd)")
    args = ap.parse_args()

    r = analyse(args.root or repo_root())
    if args.signal:
        print(r["signal"])
    elif args.next_number:
        print(f"{r['next_number']:03d}")
    elif args.json:
        print(json.dumps(r, indent=2))
    elif args.lint:
        for e in r["errors"]:
            print(f"ERROR {e}")
        for w in r["warnings"]:
            print(f"warn  {w}")
        if not r["errors"] and not r["warnings"]:
            print("issues look fine")
        sys.exit(1 if r["errors"] else 0)
    else:
        print(summary(r))


if __name__ == "__main__":
    main()
