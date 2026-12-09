#!/usr/bin/env bash
# This repo's feedback loops. Every Ralph iteration runs this before committing,
# and only commits when it exits 0. Keep it fast, non-interactive and honest.
#
# One `step` per feedback loop. The agent may ADD steps (a new test runner, a type
# checker), and is told never to remove or weaken them.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
export CI=true   # stops many tools from entering watch mode or prompting

steps=0
step() { steps=$((steps + 1)); echo "==> $*"; "$@"; }

PY=""
for cand in python3 python py; do
  if "$cand" -c 'import sys; sys.exit(0 if sys.version_info >= (3, 8) else 1)' >/dev/null 2>&1; then
    PY="$cand"
    break
  fi
done
if [ -z "$PY" ]; then
  echo "Missing dependency: Python 3.8+ (tried python3, python and py)." >&2
  exit 1
fi

# --- steps (filled in by setup; add more as the project grows) ---
step "$PY" ralph/expectations.py check
step "$PY" ralph/check_map.py
step "$PY" -m unittest discover -s tests -p "test_*.py" -v
step npm run build
step npm test
step cargo test --manifest-path src-tauri/Cargo.toml --lib --tests
step cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
# --- end of steps ---

if [ "$steps" -eq 0 ]; then
  echo "WARNING: no feedback loops configured in ralph/check.sh yet."
  echo "Setting up a test runner and adding it here is development infrastructure: do it first."
fi
echo "All $steps feedback loop(s) passed."
