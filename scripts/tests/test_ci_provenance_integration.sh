#!/usr/bin/env sh
set -eu

fail() { echo "FAIL: $1" >&2; exit 1; }

REPO_ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
WORKFLOW="$REPO_ROOT/.github/workflows/ci.yml"
[ -f "$WORKFLOW" ] || fail "missing workflow: $WORKFLOW"

assert_pattern() {
  file="$1"
  pattern="$2"
  grep -q "$pattern" "$file" || fail "$file missing pattern: $pattern"
}

assert_pattern "$WORKFLOW" "test_bench_provenance.sh"
if ! grep -B2 "test_bench_provenance.sh" "$WORKFLOW" | grep -q "runner.os"; then
  fail "Tier A must be guarded with a runner.os condition so Windows is explicit"
fi

assert_pattern "$WORKFLOW" "test_bench_provenance_artifacts.sh"
if awk '
  /^  [a-zA-Z][a-zA-Z0-9_-]*:$/ { current=$1; in_check=(current=="check:") }
  /test_bench_provenance_artifacts.sh/ { if (in_check) { print "in_check"; exit 0 } }
' "$WORKFLOW" | grep -q "in_check"; then
  fail "Tier B must not live inside the check matrix"
fi

if ! grep -q "^  performance-provenance:" "$WORKFLOW"; then
  fail "expected a dedicated 'performance-provenance:' job in the workflow"
fi
if ! awk '
  /^  performance-provenance:$/ { in_job=1; next }
  /^  [a-zA-Z][a-zA-Z0-9_-]*:$/ { in_job=0 }
  in_job && /runs-on: ubuntu-latest/ { found=1; exit 0 }
  END { exit (found ? 0 : 1) }
' "$WORKFLOW"; then
  fail "performance-provenance job must run on ubuntu-latest only"
fi

if ! awk '
  /^  performance-provenance:$/ { in_job=1; next }
  /^  [a-zA-Z][a-zA-Z0-9_-]*:$/ { in_job=0 }
  in_job && /timeout-minutes:/ { found=1; exit 0 }
  END { exit (found ? 0 : 1) }
' "$WORKFLOW"; then
  fail "performance-provenance job must declare its own timeout-minutes"
fi

echo '{"ci_provenance_integration":"pass"}'
