#!/usr/bin/env bash
# The Ralph loop, unattended (AFK). Each iteration is a fresh Antigravity CLI (agy)
# session that does one issue, commits, and exits. The loop stops when:
#   - there's nothing left to do               (exit 0)
#   - only HITL / HITL-blocked issues remain   (exit 2)
#   - no commit was made N iterations running  (exit 3, see RALPH_MAX_STALL)
#   - the iteration cap is reached             (exit 4)
#   - an iteration fails verification          (exit 5: it committed with check.sh red,
#                                               edited the harness, removed a feedback loop,
#                                               made a feat/fix commit without tests or a Red: record,
#                                               or broke docs/expectations.md (see ralph/expectations.py))
#   - agy itself fails (auth, usage limit...)  (exit 1)
#
# The script doesn't take the agent's word for anything: after every commit it re-runs
# ralph/check.sh and checks the harness wasn't touched.
#
#   bash ralph/afk.sh <max-iterations>
#
# Runs on Linux, macOS, WSL and Windows (from Git Bash, which comes with Git for Windows).
# Needs git, bash, agy (Antigravity CLI) and Python 3.
#
# Settings (environment variables):
#   RALPH_RUNNER           host | sandbox   (default: host)
#     host     runs agy directly on this machine with --mode $RALPH_MODE (default: auto,
#              which runs safe workspace edits and sandboxed commands automatically; tune
#              permissions in ~/.gemini/antigravity-cli/settings.json).
#     sandbox  runs agy inside an isolated sandbox via RALPH_SANDBOX_CMD with
#              --dangerously-skip-permissions.
#   RALPH_SANDBOX_CMD      command that starts agy in a sandbox in this repo; agy's
#                          own arguments are appended after "--"
#   RALPH_MODE             host-mode agy --mode (default: auto; also accepts accept-edits)
#   RALPH_SKIP_PERMISSIONS set to 1 to pass --dangerously-skip-permissions in host mode
#                          (default: 0; sandbox runner always enables it)
#   RALPH_MAX_STALL        stop after this many iterations in a row without a new commit (default: 2)
#   RALPH_ITER_TIMEOUT     seconds before one iteration times out (default: 3600)
#   RALPH_REQUIRE_TESTS=0  turn off the test-first check below (default: on)
#   RALPH_TEST_PATTERN     extended regex for test file paths (default: TEST_PATTERN below;
#                          setup adjusts it if this repo keeps tests somewhere unusual)
#   RALPH_ALLOW_DIRTY=1    start even with uncommitted changes (default: refuse, because the
#                          first iteration would treat them as an interrupted run)
#   RALPH_MODEL            optional --model for agy (run `agy models` to list)
#   RALPH_EFFORT           optional --effort for agy (e.g. low, medium, high, max)
#   RALPH_CONTEXT_MODE     inline | file (default: file on Windows, inline elsewhere). file passes
#                          agy a short pointer to ralph/prompt.md and ralph/.context.md instead
#                          of the whole context, because Windows caps a command line at 32,767 chars.
set -uo pipefail

if [ -z "${1:-}" ] || ! [[ "$1" =~ ^[0-9]+$ ]]; then
  echo "Usage: bash ralph/afk.sh <max-iterations>" >&2
  exit 1
fi
max_iter="$1"

cd "$(git rev-parse --show-toplevel)" || { echo "Not inside a git repo." >&2; exit 1; }

RUNNER="${RALPH_RUNNER:-host}"
SANDBOX_CMD="${RALPH_SANDBOX_CMD:-}"
AGY_MODE="${RALPH_MODE:-auto}"
SKIP_PERMS="${RALPH_SKIP_PERMISSIONS:-0}"
MAX_STALL="${RALPH_MAX_STALL:-2}"
ITER_TIMEOUT="${RALPH_ITER_TIMEOUT:-3600}"
# Paths that count as tests: tests/, test/, spec/, __tests__/ folders, and the usual file
# naming conventions of Python, JS/TS, Go, Ruby, Java/Kotlin, C#, Elixir and Rust.
TEST_PATTERN='(^|/)(tests?|specs?|__tests__|testing)/|(^|/)test_[^/]*\.py$|_test\.(py|go|exs|rs)$|\.(test|spec)\.[cm]?[jt]sx?$|_spec\.rb$|Tests?\.(java|kt|cs)$'
TEST_PATTERN="${RALPH_TEST_PATTERN:-$TEST_PATTERN}"
REQUIRE_TESTS="${RALPH_REQUIRE_TESTS:-1}"
HARNESS=(ralph/prompt.md ralph/afk.sh ralph/once.sh ralph/context.sh ralph/issues_status.py ralph/expectations.py)

# Python 3 under whatever name this OS uses. The Windows Store "python3" stub exists but
# fails when run, so test that each candidate actually runs.
PY=""
for cand in python3 python py; do
  if "$cand" -c 'import sys; sys.exit(0 if sys.version_info >= (3, 8) else 1)' >/dev/null 2>&1; then PY="$cand"; break; fi
done
if [ -z "$PY" ]; then
  echo "Missing dependency: Python 3 (tried python3, python and py). On Windows, install it from python.org." >&2; exit 1
fi
if [ "$RUNNER" = host ] && ! command -v agy >/dev/null 2>&1; then
  echo "Missing dependency: agy (Antigravity CLI). Install it and ensure it is on PATH." >&2; exit 1
fi
if [ "$RUNNER" = sandbox ] && [ -z "$SANDBOX_CMD" ]; then
  echo "RALPH_RUNNER=sandbox requires RALPH_SANDBOX_CMD to be set." >&2; exit 1
fi
case "$(uname -s 2>/dev/null)" in
  MINGW*|MSYS*|CYGWIN*) export RALPH_CONTEXT_MODE="${RALPH_CONTEXT_MODE:-file}" ;;
esac

extra_args=()
[ -n "${RALPH_MODEL:-}" ] && extra_args+=(--model "$RALPH_MODEL")
[ -n "${RALPH_EFFORT:-}" ] && extra_args+=(--effort "$RALPH_EFFORT")

# Reads agy's stream-json output: logs every event, and prints assistant text & tool activity live.
STREAM_PY='
import json, sys
try:
    sys.stdout.reconfigure(encoding="utf-8", errors="replace", newline="\n")
except (AttributeError, ValueError):
    pass
in_delta = False
with open(sys.argv[1], "w", encoding="utf-8", newline="\n") as log:
    for raw in sys.stdin.buffer:
        line = raw.decode("utf-8", "replace").strip()
        if not line.startswith("{"):
            continue
        log.write(line + "\n")
        log.flush()
        try:
            event = json.loads(line)
        except ValueError:
            continue
        ev = event.get("event") or event.get("type")
        if ev == "step_update":
            su = event.get("step_update") or {}
            stype = su.get("step_type")
            if stype == "agent_response":
                delta = su.get("text_delta")
                if isinstance(delta, str) and delta:
                    sys.stdout.write(delta)
                    in_delta = True
                    sys.stdout.flush()
                if su.get("state") == "DONE" and in_delta:
                    sys.stdout.write("\n")
                    sys.stdout.flush()
                    in_delta = False
            elif stype == "tool" and su.get("state") == "ACTIVE":
                if in_delta:
                    sys.stdout.write("\n")
                    in_delta = False
                tname = su.get("tool_name") or (su.get("tool_info") or {}).get("name") or "tool"
                params = (su.get("tool_info") or {}).get("parameters") or {}
                hint = params.get("CommandLine") or params.get("Path") or params.get("TargetFile") or ""
                if isinstance(hint, str) and len(hint) > 80:
                    hint = hint[:77] + "..."
                sys.stdout.write(f"  [{tname}] {hint}\n" if hint else f"  [{tname}]\n")
                sys.stdout.flush()
        elif ev == "message" and event.get("role") == "assistant":
            content = event.get("content")
            if isinstance(content, str) and content:
                if event.get("delta"):
                    sys.stdout.write(content)
                    in_delta = True
                else:
                    if in_delta:
                        sys.stdout.write("\n")
                        in_delta = False
                    sys.stdout.write(content + "\n\n")
                sys.stdout.flush()
        elif ev == "result" and in_delta:
            sys.stdout.write("\n")
            sys.stdout.flush()
            in_delta = False
'

# Pulls the final response text and terminal status out of a log.
# Usage: python -c "$RESULT_PY" <log> [text|status]
RESULT_PY='
import json, sys
mode = sys.argv[2] if len(sys.argv) > 2 else "text"
response = ""
status = ""
chunks = []
with open(sys.argv[1], encoding="utf-8", errors="replace") as fh:
    for line in fh:
        try:
            event = json.loads(line)
        except ValueError:
            continue
        ev = event.get("event") or event.get("type")
        if ev == "step_update":
            su = event.get("step_update") or {}
            if su.get("step_type") == "agent_response":
                delta = su.get("text_delta")
                if isinstance(delta, str) and delta:
                    chunks.append(delta)
        elif ev == "message" and event.get("role") == "assistant":
            content = event.get("content")
            if isinstance(content, str) and content:
                chunks.append(content)
        elif ev == "result":
            res = event.get("result") if isinstance(event.get("result"), dict) else event
            if isinstance(res.get("status"), str):
                status = res["status"]
            if isinstance(res.get("response"), str) and res["response"]:
                response = res["response"]
            elif isinstance(res.get("result"), str) and res["result"]:
                response = res["result"]
if not response and chunks:
    response = "".join(chunks)
try:
    sys.stdout.reconfigure(encoding="utf-8", errors="replace", newline="\n")
except (AttributeError, ValueError):
    pass
sys.stdout.write((status if mode == "status" else response) + "\n")
'

if [ -n "$(git status --porcelain)" ] && [ "${RALPH_ALLOW_DIRTY:-0}" != 1 ]; then
  echo "Uncommitted changes in the repo. Commit or stash them first (or set RALPH_ALLOW_DIRTY=1):" >&2
  git status --short >&2
  exit 1
fi

start_sha="$(git rev-parse HEAD 2>/dev/null || echo none)"
echo "Starting at $start_sha on branch $(git rev-parse --abbrev-ref HEAD 2>/dev/null || echo unborn)."
if [ "$start_sha" != none ]; then
  echo "To undo everything this run commits: git reset --hard $start_sha"
fi

review_hint() {
  local now_sha
  now_sha="$(git rev-parse HEAD 2>/dev/null || echo none)"
  if [ "$now_sha" != "$start_sha" ] && [ "$now_sha" != none ]; then
    echo
    if [ "$start_sha" != none ]; then
      echo "Next: review what this run built with /qa-plan (range: --since $start_sha)."
    else
      echo "Next: review what this run built with /qa-plan."
    fi
  fi
}
trap review_hint EXIT

mkdir -p ralph/logs
trap 'echo; echo "Interrupted."; exit 130' INT

verify_iteration() {
  local iter="$1" before="$2" after="$3" log_file="$4"
  local commits touched c subject

  if [ "$before" != none ]; then
    touched="$(git -c core.quotepath=false diff --name-only "$before" "$after" -- "${HARNESS[@]}")"
    if [ -n "$touched" ]; then
      echo "Verification failed: iteration $iter edited the harness ($touched). Review: git diff $before $after" >&2
      return 5
    fi
    if git diff "$before" "$after" -- ralph/check.sh | grep -qE '^-[[:space:]]*step[[:space:]]'; then
      echo "Verification failed: iteration $iter removed a step from ralph/check.sh. Review: git diff $before $after -- ralph/check.sh" >&2
      return 5
    fi
    commits="$(git rev-list "$before..$after")"
  else
    commits="$(git rev-list "$after")"
  fi

  if [ "$REQUIRE_TESTS" = 1 ]; then
    # Test-first evidence: every feat/fix commit must change tests and record what failed first.
    for c in $commits; do
      subject="$(git log -1 --format=%s "$c")"
      [[ "$subject" =~ ^(feat|fix)(\(|:|!) ]] || continue
      if ! git -c core.quotepath=false diff-tree --root -m --no-commit-id --name-only -r "$c" | grep -qE "$TEST_PATTERN"; then
        echo "Verification failed: '$subject' ($c) changes behavior but no test files." >&2
        echo "(If tests live somewhere unusual, set RALPH_TEST_PATTERN.)" >&2
        return 5
      fi
      if ! git log -1 --format=%B "$c" | grep -qE '^Red:'; then
        echo "Verification failed: '$subject' ($c) has no 'Red:' section, so there's no record of a test failing first." >&2
        return 5
      fi
    done
  fi

  if [ "$before" != none ]; then
    if ! "$PY" ralph/expectations.py guard "$before" "$after"; then
      echo "Verification failed: iteration $iter broke an agreed expectation (docs/expectations.md). Review: git diff $before $after" >&2
      return 5
    fi
  fi

  echo "Verifying with ralph/check.sh..."
  if ! bash ralph/check.sh > "${log_file%.jsonl}.check.txt" 2>&1; then
    echo "Verification failed: iteration $iter committed ($after) but ralph/check.sh is red. Output: ${log_file%.jsonl}.check.txt" >&2
    return 5
  fi
  return 0
}

stall=0
for ((i = 1; i <= max_iter; i++)); do
  # Cheap, deterministic check first: don't spend a session if nothing is eligible.
  sig="$("$PY" ralph/issues_status.py --signal)"
  sig="${sig%$'\r'}"
  if [ "$sig" = DONE ]; then
    echo "Ralph complete: no open issues left (before iteration $i)."; exit 0
  elif [ "$sig" = NEEDS_HUMAN ]; then
    echo "Ralph is waiting on you: no AFK issue is eligible."; echo
    "$PY" ralph/issues_status.py; exit 2
  fi

  echo "━━━ Ralph iteration $i/$max_iter ($(date '+%H:%M:%S')) ━━━"
  head_before="$(git rev-parse HEAD 2>/dev/null || echo none)"
  log="ralph/logs/$(date '+%Y%m%d-%H%M%S')-$$-iter$i.jsonl"
  err_log="${log%.jsonl}.stderr.txt"
  ctx="$(bash ralph/context.sh)"

  agy_args=(-p "$ctx" --output-format stream-json --print-timeout "${ITER_TIMEOUT}s" ${extra_args[@]+"${extra_args[@]}"})
  if [ "$RUNNER" = sandbox ]; then
    # shellcheck disable=SC2086  # SANDBOX_CMD is meant to be word-split
    $SANDBOX_CMD -- "${agy_args[@]}" --dangerously-skip-permissions \
      2>"$err_log" | "$PY" -u -c "$STREAM_PY" "$log"
    status=${PIPESTATUS[0]}
  else
    perm_args=(--mode "$AGY_MODE")
    [ "$SKIP_PERMS" = 1 ] && perm_args=(--dangerously-skip-permissions)
    agy "${agy_args[@]}" "${perm_args[@]}" \
      2>"$err_log" | "$PY" -u -c "$STREAM_PY" "$log"
    status=${PIPESTATUS[0]}
  fi

  result="$("$PY" -c "$RESULT_PY" "$log" text 2>/dev/null)"
  result="${result%$'\r'}"
  res_status="$("$PY" -c "$RESULT_PY" "$log" status 2>/dev/null)"
  res_status="${res_status%$'\r'}"

  if [ "$status" -eq 124 ] || [ "$res_status" = CANCELED ] || [ "$res_status" = TIMEOUT ]; then
    echo "Iteration $i hit the ${ITER_TIMEOUT}s timeout or was canceled. Log: $log" >&2
    [ -s "$err_log" ] && cat "$err_log" >&2
  elif [ "$status" -ne 0 ] || { [ -n "$res_status" ] && [ "$res_status" != SUCCESS ]; }; then
    echo "agy failed (exit=$status, status=${res_status:-none}; auth? usage limit?). Log: $log" >&2
    [ -s "$err_log" ] && cat "$err_log" >&2
    exit 1
  fi

  # Verify any new commits BEFORE honoring <promise> stop signals, so even the final commit is verified.
  head_after="$(git rev-parse HEAD 2>/dev/null || echo none)"
  if [ "$head_after" != "$head_before" ] && [ "$head_after" != none ]; then
    verify_iteration "$i" "$head_before" "$head_after" "$log" || exit $?
  fi
  if [ -n "$(git status --porcelain)" ]; then
    echo "Note: iteration $i left uncommitted changes; the next iteration will treat them as interrupted work."
  fi

  if [[ "$result" == *"<promise>NO MORE TASKS</promise>"* ]]; then
    echo "Ralph complete after $i iteration(s)."; exit 0
  fi
  if [[ "$result" == *"<promise>NEEDS HUMAN</promise>"* ]]; then
    echo "Ralph is waiting on you after $i iteration(s)."
    echo; "$PY" ralph/issues_status.py
    exit 2
  fi

  if [ "$head_after" = "$head_before" ]; then
    stall=$((stall + 1))
    echo "No new commit this iteration ($stall/$MAX_STALL)."
    if [ "$stall" -ge "$MAX_STALL" ]; then
      echo "Stopping: $MAX_STALL iterations in a row without a commit. Check the latest log: $log" >&2
      exit 3
    fi
  else
    stall=0
  fi
done

echo "Reached the iteration cap ($max_iter)."
"$PY" ralph/issues_status.py
exit 4
