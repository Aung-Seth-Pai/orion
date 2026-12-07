#!/usr/bin/env bash
# One Ralph iteration, interactive, with you watching (human in the loop).
# Run this a few times before going AFK: it's how you find out whether the
# prompt, the feedback loops and the issues are good enough to leave alone.
#
#   bash ralph/once.sh
#
# On Windows, run it from Git Bash in Windows Terminal.
#
# Settings (environment variables):
#   RALPH_ONCE_MODE   Antigravity CLI --mode (default: accept-edits, so workspace
#                     file edits go through and shell commands still ask you)
#   RALPH_MODEL       optional --model for agy
#   RALPH_EFFORT      optional --effort for agy
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"

if ! command -v agy >/dev/null 2>&1; then
  echo "Missing dependency: agy (Antigravity CLI). Install it and ensure it is on PATH." >&2
  exit 1
fi

for cand in python3 python py; do
  if "$cand" -c 'import sys; sys.exit(0 if sys.version_info >= (3, 8) else 1)' >/dev/null 2>&1; then
    "$cand" ralph/issues_status.py
    echo
    break
  fi
done
case "$(uname -s 2>/dev/null)" in
  MINGW*|MSYS*|CYGWIN*) export RALPH_CONTEXT_MODE="${RALPH_CONTEXT_MODE:-file}" ;;
esac

extra_args=()
[ -n "${RALPH_MODEL:-}" ] && extra_args+=(--model "$RALPH_MODEL")
[ -n "${RALPH_EFFORT:-}" ] && extra_args+=(--effort "$RALPH_EFFORT")

ctx="$(bash ralph/context.sh)"
exec agy --mode "${RALPH_ONCE_MODE:-accept-edits}" ${extra_args[@]+"${extra_args[@]}"} --prompt-interactive "$ctx"
