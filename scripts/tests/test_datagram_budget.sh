#!/usr/bin/env sh
# M068 regression: datagram budget analyzer (robust estimator + classes).
#
# Proves scripts/datagram_budget.py still:
# - passes its inline fixture (healthy, genuine violation, shared slow
#   round, incomplete sample set, partial selection, zero denominator);
# - exits 1 and names the violating ratio for a genuine budget violation;
# - exits 3 and reports inconclusive for an undecidable sample set, so a
#   measurement-quality failure is never converted into a pass;
# and that scripts/benchmark_datagram.sh delegates its budget decision to
# the analyzer (one authority), that the M048 Tier B script still runs a
# shortened datagram workload, and that scripts/check.sh invokes this test.
set -eu

fail() { echo "FAIL: $1" >&2; exit 1; }

REPO_ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
GUARD="$REPO_ROOT/scripts/datagram_budget.py"
WRAPPER="$REPO_ROOT/scripts/benchmark_datagram.sh"
TIERB="$REPO_ROOT/scripts/tests/test_bench_provenance_artifacts.sh"
CHECK_SH="$REPO_ROOT/scripts/check.sh"
[ -f "$GUARD" ] || fail "missing analyzer: $GUARD"

# 1. Inline fixture.
python3 "$GUARD" --fixture || fail "fixture self-test failed"

# 2. One budget authority: the wrapper delegates, it does not re-implement
#    the comparison inline.
grep -q 'datagram_budget\.py' "$WRAPPER" \
  || fail "benchmark_datagram.sh must delegate to datagram_budget.py"
if grep -q 'minimum_matched_throughput_ratio' "$WRAPPER"; then
  fail "benchmark_datagram.sh must not re-implement the budget thresholds"
fi

# 3. The M048 Tier B gate still runs a shortened datagram workload.
grep -q 'EGGCHAOS_DATAGRAM_BENCH_DATAGRAMS' "$TIERB" \
  || fail "Tier B script must keep the shortened datagram workload"
grep -q 'EGGCHAOS_DATAGRAM_BENCH_ROUNDS' "$TIERB" \
  || fail "Tier B script must keep the multi-round datagram workload"

# 4. End-to-end exit-code contract on synthetic reports.
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT HUP INT TERM
python3 - "$GUARD" "$WORK" <<'PY'
import json
import subprocess
import sys

guard, work = sys.argv[1], sys.argv[2]

CASES = (
    ("direct_udp_echo", 60000.0, 40),
    ("fixed_target_empty_plan", 54000.0, 52),
    ("bare_fixed_target_relay", 58000.0, 48),
    ("direct_windowed", 50000.0, 60),
    ("bare_windowed", 48000.0, 62),
    ("empty_plan_windowed", 46000.0, 64),
)


def report(rounds, proxied_scale=1.0):
    samples = []
    for rnd in range(rounds):
        for name, throughput, p95 in CASES:
            if name == "fixed_target_empty_plan":
                throughput *= proxied_scale
            samples.append(
                {
                    "round": rnd,
                    "name": name,
                    "datagrams_per_second": throughput,
                    "p95_micros": p95,
                }
            )
    return {"platform": "synthetic", "arch": "synthetic", "samples": samples}


def run(document):
    path = work + "/report.json"
    with open(path, "w", encoding="utf-8") as destination:
        json.dump(document, destination)
    return subprocess.run(
        [sys.executable, guard, path], capture_output=True, text=True
    )


healthy = run(report(5))
assert healthy.returncode == 0, healthy.stderr
assert json.loads(healthy.stdout)["datagram_budget"] == "pass"

broken = run(report(5, proxied_scale=0.4))
assert broken.returncode == 1, broken.stderr
assert "budget violation: matched_empty_over_bare_throughput" in broken.stderr, broken.stderr
assert json.loads(broken.stdout)["datagram_budget"] == "violation"

incomplete = run(report(2))
assert incomplete.returncode == 3, incomplete.stderr
assert json.loads(incomplete.stdout)["datagram_budget"] == "inconclusive"
assert "measurement quality is insufficient" in incomplete.stderr, incomplete.stderr
PY

# 5. Wiring: this test runs from scripts/check.sh.
grep -q "test_datagram_budget\.sh" "$CHECK_SH" \
  || fail "scripts/check.sh must invoke test_datagram_budget.sh"

echo '{"datagram_budget":"pass"}'
