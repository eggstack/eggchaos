#!/usr/bin/env sh
set -eu

fail() { echo "FAIL: $1" >&2; exit 1; }

REPO_ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
GUARD="$REPO_ROOT/scripts/check_action_pins.py"
WORKFLOW="$REPO_ROOT/.github/workflows/ci.yml"
CHECK_SH="$REPO_ROOT/scripts/check.sh"
[ -f "$GUARD" ] || fail "missing guard: $GUARD"

python3 "$GUARD" --fixture || fail "fixture self-test failed"

python3 "$GUARD" --check || fail "real-tree --check failed"

grep -q "test_action_pins\.sh" "$CHECK_SH" \
  || fail "scripts/check.sh must invoke test_action_pins.sh"
[ -f "$WORKFLOW" ] || fail "missing workflow: $WORKFLOW"
if ! awk '
  /^  language-clients:$/ { in_job=1; next }
  /^  [a-zA-Z][a-zA-Z0-9_-]*:$/ { in_job=0 }
  in_job && /check_action_pins\.py --check/ { found=1; exit 0 }
  END { exit (found ? 0 : 1) }
' "$WORKFLOW"; then
  fail "language-clients job must invoke check_action_pins.py --check"
fi
if grep -q "^  action-pins:" "$WORKFLOW"; then
  fail "must not add a dedicated action-pins CI job"
fi

echo '{"action_pins":"pass"}'
