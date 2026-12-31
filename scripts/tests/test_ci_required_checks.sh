#!/usr/bin/env sh
set -eu

fail() { echo "FAIL: $1" >&2; exit 1; }

REPO_ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
GUARD="$REPO_ROOT/scripts/check_ci_required_checks.py"
CONTRACT="$REPO_ROOT/.github/required-checks.json"
WORKFLOW="$REPO_ROOT/.github/workflows/ci.yml"
CHECK_SH="$REPO_ROOT/scripts/check.sh"
[ -f "$GUARD" ] || fail "missing guard: $GUARD"
[ -f "$CONTRACT" ] || fail "missing contract: $CONTRACT"

python3 "$GUARD" --fixture || fail "fixture self-test failed"

python3 "$GUARD" --check || fail "real-tree --check failed"

grep -q '"id": 27505299' "$CONTRACT" \
  || fail "contract must record ruleset 27505299"
grep -q '"strict_required_status_checks_policy": true' "$CONTRACT" \
  || fail "contract must record strict required-status-checks policy"

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT HUP INT TERM
cp -R "$REPO_ROOT/.github" "$WORK/.github"
python3 - "$WORK" "$REPO_ROOT" <<'PY'
import sys
from pathlib import Path

work = Path(sys.argv[1])
repo = Path(sys.argv[2])
sys.path.insert(0, str(repo / "scripts"))
import check_ci_required_checks as guard

ci = work / ".github" / "workflows" / "ci.yml"
baseline = ci.read_text(encoding="utf-8")
assert guard.check_tree(work) == [], guard.check_tree(work)

# Renaming the producing job removes every check (os) context.
ci.write_text(baseline.replace("\n  check:\n", "\n  checks:\n"), encoding="utf-8")
errors = guard.check_tree(work)
assert any("no longer exists" in error for error in errors), errors
ci.write_text(baseline, encoding="utf-8")

# Reintroducing the unqualified push trigger duplicates PR validation.
ci.write_text(
    baseline.replace("  push:\n    branches: [main]", "  push:"),
    encoding="utf-8",
)
errors = guard.check_tree(work)
assert any("unqualified push" in error for error in errors), errors
ci.write_text(baseline, encoding="utf-8")

# Dropping concurrency control leaves a superseded run to time out.
ci.write_text(baseline.replace("concurrency:\n", ""), encoding="utf-8")
errors = guard.check_tree(work)
assert any("concurrency" in error for error in errors), errors
ci.write_text(baseline, encoding="utf-8")

# A contract that stops recording the strict policy fails closed.
contract = work / ".github" / "required-checks.json"
original = contract.read_text(encoding="utf-8")
contract.write_text(
    original.replace(
        '"strict_required_status_checks_policy": true',
        '"strict_required_status_checks_policy": false',
    ),
    encoding="utf-8",
)
errors = guard.check_tree(work)
assert any("strict policy" in error for error in errors), errors
contract.write_text(original, encoding="utf-8")

assert guard.check_tree(work) == [], guard.check_tree(work)
PY

grep -q "test_ci_required_checks\.sh" "$CHECK_SH" \
  || fail "scripts/check.sh must invoke test_ci_required_checks.sh"
if ! awk '
  /^  language-clients:$/ { in_job=1; next }
  /^  [a-zA-Z][a-zA-Z0-9_-]*:$/ { in_job=0 }
  in_job && /check_ci_required_checks\.py --check/ { found=1; exit 0 }
  END { exit (found ? 0 : 1) }
' "$WORKFLOW"; then
  fail "language-clients job must invoke check_ci_required_checks.py --check"
fi

echo '{"ci_required_checks":"pass"}'
