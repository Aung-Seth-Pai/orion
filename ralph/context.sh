#!/usr/bin/env bash
# Builds the context for one Ralph iteration: issue status, recent commits, finished
# issues, the compromises register, the expectations, and every open issue file.
#
# Context is written to ralph/.context.md; instructions remain in ralph/prompt.md so
# file-read limits (e.g. 800 lines / 46 KB per read) can never truncate the prompt.
#
# What's printed depends on RALPH_CONTEXT_MODE:
#   inline (default)  context + prompt together, unless the combined payload is too big
#                     for one command-line argument; then a pointer to ralph/.context.md
#                     followed by ralph/prompt.md
#   file              a short pointer to ralph/prompt.md and ralph/.context.md. afk.sh
#                     sets this on Windows, which caps a command line at 32,767 characters.
set -euo pipefail
cd "$(git rev-parse --show-toplevel 2>/dev/null || pwd)"

COMMITS="${RALPH_COMMITS:-5}"
MODE="${RALPH_CONTEXT_MODE:-inline}"
PY=""
for cand in python3 python py; do
  if "$cand" -c 'import sys; sys.exit(0 if sys.version_info >= (3, 8) else 1)' >/dev/null 2>&1; then PY="$cand"; break; fi
done
INLINE_LIMIT="${RALPH_INLINE_LIMIT:-100000}"   # bytes; one argv string is capped at 128 KiB on Linux
out="ralph/.context.md"

{
  echo "# RALPH CONTEXT (generated $(date '+%Y-%m-%d %H:%M'))"
  echo
  echo "## Issue status"
  if [ -n "$PY" ] && [ -f ralph/issues_status.py ]; then
    "$PY" ralph/issues_status.py || echo "(issues_status.py failed; work the status out from the files)"
  else
    echo "(Python not available; work out eligibility from the files below)"
  fi
  echo
  echo "## Last $COMMITS commits"
  git log -n "$COMMITS" --format="%H%n%ad%n%B---" --date=short 2>/dev/null || echo "No commits found"
  echo
  echo "## Finished issues (issues/done/)"
  if compgen -G "issues/done/*.md" >/dev/null; then
    for f in issues/done/*.md; do echo "- ${f#issues/done/}"; done
  else
    echo "None yet"
  fi
  echo
  echo "## Compromises register (issues/compromises.md)"
  if [ -f issues/compromises.md ]; then cat issues/compromises.md; else echo "No register yet"; fi
  echo
  if [ -f docs/expectations.md ]; then
    echo "## Expectations (docs/expectations.md): what this codebase must keep doing"
    cat docs/expectations.md
    echo
  fi
  echo "## Open issues"
  if compgen -G "issues/[0-9][0-9][0-9]*-*.md" >/dev/null; then
    for f in issues/[0-9][0-9][0-9]*-*.md; do
      echo
      echo "=== FILE: $f ==="
      cat "$f"
    done
  else
    echo "No open issue files found"
  fi
  echo
  echo "(The parent PRD is not inlined: read the sections of issues/prd.md, or whatever the issue's Parent PRD points to, as you need them.)"
} > "$out"

ctx_size=$(wc -c < "$out")
prompt_size=$(wc -c < ralph/prompt.md)
total_size=$((ctx_size + prompt_size + 2))

if [ "$MODE" = file ]; then
  echo "Read ralph/prompt.md first for your instructions (RALPH ITERATION), then read the entire file ralph/.context.md (in chunks if it exceeds your file-read line or byte limit) for this iteration's context. Then follow those instructions."
elif [ "$total_size" -le "$INLINE_LIMIT" ]; then
  cat "$out"
  echo
  cat ralph/prompt.md
else
  echo "# RALPH CONTEXT"
  echo
  echo "The context for this iteration is ${ctx_size} bytes, too large to inline. It is in ralph/.context.md."
  echo "Read the entire file ralph/.context.md (in chunks if it exceeds your file-read line or byte limit) before doing anything else."
  echo
  cat ralph/prompt.md
fi
