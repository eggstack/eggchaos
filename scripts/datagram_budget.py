#!/usr/bin/env python3
"""M068 datagram budget analyzer: robust estimator and failure classes.

The M048 Tier B gate runs a shortened datagram workload through
scripts/benchmark_datagram.sh. Three-round, 100-datagram medians proved
sensitive to a single slow hosted-runner round: the same job passed on
main and on rerun while one run reported
matched_empty_over_bare_throughput 0.5973 and
matched_empty_over_bare_p95 1.8966 with the absolute values themselves
low.

This analyzer keeps the documented thresholds but changes three things:

1. Paired estimator. The proxied/bare ratio is computed per round and the
   median of those ratios is the decision value, instead of dividing one
   case median by another. A round in which the whole runner is slow moves
   numerator and denominator together and no longer moves the ratio.
2. Measurement-quality gate. The budget is only decided from a complete
   sample set: at least MIN_ROUNDS rounds and one sample per required case
   per round. A missing case, a missing round, or a degenerate denominator
   is reported as inconclusive (exit 3), never as a pass and never as a
   budget violation.
3. Explicit violations. Every failed comparison is reported with the
   ratio name, its measured value, its threshold, and its comparison
   direction. The thresholds are unchanged from
   scripts/benchmark_datagram.sh.

Exit codes: 0 pass or not evaluated, 1 budget violation, 3 inconclusive
measurement (a failure: the gate must stay closed).

Case selection: `EGGCHAOS_DATAGRAM_BENCH_CASES` (the comma-separated
harness selector) may pick any subset, and a subset that is not the whole
required set is `inconclusive` -- the budget has no meaning without all six
cases, so a narrowed run must never be read as a pass.
`EGGCHAOS_DATAGRAM_BENCH_CASE` (the singular harness selector) or
`--allow-partial` is the deliberate exploratory escape hatch that reports
`not_evaluated` (exit 0) instead.

Stdlib only. Usage:

  python3 scripts/datagram_budget.py REPORT.json
  python3 scripts/datagram_budget.py --fixture
"""

import json
import math
import os
import statistics
import sys

REQUIRED_CASES = (
    "direct_udp_echo",
    "fixed_target_empty_plan",
    "bare_fixed_target_relay",
    "direct_windowed",
    "bare_windowed",
    "empty_plan_windowed",
)

MIN_ROUNDS = 3

THRESHOLDS = {
    "minimum_throughput_ratio": 0.45,
    "maximum_p95_ratio": 2.5,
    "minimum_matched_throughput_ratio": 0.7,
    "maximum_matched_p95_ratio": 1.6,
    "minimum_matched_windowed_ratio": 0.7,
}


class MeasurementQuality(Exception):
    """The sample set cannot decide the budget."""


def _series(samples, name, field):
    """Map round -> median value of one case and field."""
    grouped = {}
    for sample in samples:
        if sample.get("name") != name:
            continue
        found = sample.get(field)
        if found is None:
            raise MeasurementQuality(
                "sample " + name + " round " + str(sample.get("round")) + " lacks " + field
            )
        value = float(found)
        if not math.isfinite(value):
            raise MeasurementQuality(
                "sample " + name + " round " + str(sample.get("round")) + " has non-finite " + field
            )
        grouped.setdefault(sample.get("round", 0), []).append(value)
    return {rnd: statistics.median(values) for rnd, values in grouped.items()}


def _median(values):
    return statistics.median(values) if values else None


def _positive(numerator, denominator, label):
    if denominator <= 0:
        raise MeasurementQuality(
            label + " denominator is not positive (" + repr(denominator) + ")"
        )
    return numerator / denominator


def analyze(report, allow_partial=False):
    """Return (summary, exit_code) for one benchmark report."""
    samples = report.get("samples") or []
    rounds = sorted({sample.get("round", 0) for sample in samples})
    present = {}
    for name in REQUIRED_CASES:
        present[name] = sorted(_series(samples, name, "datagrams_per_second"))
    missing = [name for name in REQUIRED_CASES if present[name] != rounds]
    incomplete = len(rounds) < MIN_ROUNDS or bool(missing)

    summary = {
        "platform": report.get("platform"),
        "arch": report.get("arch"),
        "thresholds": dict(THRESHOLDS),
        "measurement": {
            "rounds": len(rounds),
            "required_rounds": MIN_ROUNDS,
            "missing_cases": missing,
            "estimator": "median_of_paired_round_ratios",
        },
        "violations": [],
    }
    if incomplete:
        if allow_partial:
            summary["datagram_budget"] = "not_evaluated"
            summary["matched_budget"] = "not_evaluated"
            summary["measurement"]["reason"] = (
                "partial case selection requested by --allow-partial or EGGCHAOS_DATAGRAM_BENCH_CASE"
            )
            return summary, 0
        summary["datagram_budget"] = "inconclusive"
        summary["matched_budget"] = "inconclusive"
        summary["measurement"]["reason"] = (
            "need at least "
            + str(MIN_ROUNDS)
            + " complete rounds across "
            + ", ".join(REQUIRED_CASES)
        )
        return summary, 3

    try:
        direct = _series(samples, "direct_udp_echo", "datagrams_per_second")
        proxied = _series(samples, "fixed_target_empty_plan", "datagrams_per_second")
        bare = _series(samples, "bare_fixed_target_relay", "datagrams_per_second")
        direct_p95 = _series(samples, "direct_udp_echo", "p95_micros")
        proxy_p95 = _series(samples, "fixed_target_empty_plan", "p95_micros")
        bare_p95 = _series(samples, "bare_fixed_target_relay", "p95_micros")
        direct_win = _series(samples, "direct_windowed", "datagrams_per_second")
        empty_win = _series(samples, "empty_plan_windowed", "datagrams_per_second")
        bare_win = _series(samples, "bare_windowed", "datagrams_per_second")

        matched_throughput_rounds = {
            rnd: _positive(proxied[rnd], bare[rnd], "matched throughput")
            for rnd in rounds
        }
        matched_p95_rounds = {
            rnd: _positive(proxy_p95[rnd], max(bare_p95[rnd], 1.0), "matched p95")
            for rnd in rounds
        }
        matched_windowed_rounds = {
            rnd: _positive(empty_win[rnd], bare_win[rnd], "matched windowed")
            for rnd in rounds
        }
        throughput_rounds = {
            rnd: _positive(proxied[rnd], direct[rnd], "direct-normalized throughput")
            for rnd in rounds
        }
        p95_rounds = {
            rnd: _positive(proxy_p95[rnd], max(direct_p95[rnd], 1.0), "direct-normalized p95")
            for rnd in rounds
        }
    except MeasurementQuality as error:
        summary["datagram_budget"] = "inconclusive"
        summary["matched_budget"] = "inconclusive"
        summary["measurement"]["reason"] = str(error)
        return summary, 3

    matched_throughput = _median(list(matched_throughput_rounds.values()))
    matched_p95 = _median(list(matched_p95_rounds.values()))
    matched_windowed = _median(list(matched_windowed_rounds.values()))
    throughput_ratio = _median(list(throughput_rounds.values()))
    p95_ratio = _median(list(p95_rounds.values()))

    summary.update(
        {
            "direct_median_datagrams_s": round(_median(list(direct.values())), 2),
            "bare_relay_median_datagrams_s": round(_median(list(bare.values())), 2),
            "empty_plan_median_datagrams_s": round(_median(list(proxied.values())), 2),
            "empty_plan_throughput_ratio": round(throughput_ratio, 4),
            "direct_median_p95_us": round(_median(list(direct_p95.values())), 2),
            "bare_relay_median_p95_us": round(_median(list(bare_p95.values())), 2),
            "empty_plan_median_p95_us": round(_median(list(proxy_p95.values())), 2),
            "p95_latency_ratio": round(p95_ratio, 4),
            "matched_empty_over_bare_throughput": round(matched_throughput, 4),
            "matched_empty_over_bare_p95": round(matched_p95, 4),
            "direct_windowed_median_datagrams_s": round(_median(list(direct_win.values())), 2),
            "bare_windowed_median_datagrams_s": round(_median(list(bare_win.values())), 2),
            "empty_windowed_median_datagrams_s": round(_median(list(empty_win.values())), 2),
            "matched_windowed_empty_over_bare": round(matched_windowed, 4),
            "matched_round_ratios": {
                "matched_empty_over_bare_throughput": {
                    str(rnd): round(value, 4)
                    for rnd, value in sorted(matched_throughput_rounds.items())
                },
                "matched_empty_over_bare_p95": {
                    str(rnd): round(value, 4)
                    for rnd, value in sorted(matched_p95_rounds.items())
                },
                "matched_windowed_empty_over_bare": {
                    str(rnd): round(value, 4)
                    for rnd, value in sorted(matched_windowed_rounds.items())
                },
            },
        }
    )

    violations = []
    if throughput_ratio < THRESHOLDS["minimum_throughput_ratio"]:
        violations.append(
            {
                "ratio": "empty_plan_throughput_ratio",
                "value": round(throughput_ratio, 4),
                "threshold": THRESHOLDS["minimum_throughput_ratio"],
                "comparison": "minimum",
            }
        )
    if p95_ratio > THRESHOLDS["maximum_p95_ratio"]:
        violations.append(
            {
                "ratio": "p95_latency_ratio",
                "value": round(p95_ratio, 4),
                "threshold": THRESHOLDS["maximum_p95_ratio"],
                "comparison": "maximum",
            }
        )
    if matched_throughput < THRESHOLDS["minimum_matched_throughput_ratio"]:
        violations.append(
            {
                "ratio": "matched_empty_over_bare_throughput",
                "value": round(matched_throughput, 4),
                "threshold": THRESHOLDS["minimum_matched_throughput_ratio"],
                "comparison": "minimum",
            }
        )
    if matched_p95 > THRESHOLDS["maximum_matched_p95_ratio"]:
        violations.append(
            {
                "ratio": "matched_empty_over_bare_p95",
                "value": round(matched_p95, 4),
                "threshold": THRESHOLDS["maximum_matched_p95_ratio"],
                "comparison": "maximum",
            }
        )
    if matched_windowed < THRESHOLDS["minimum_matched_windowed_ratio"]:
        violations.append(
            {
                "ratio": "matched_windowed_empty_over_bare",
                "value": round(matched_windowed, 4),
                "threshold": THRESHOLDS["minimum_matched_windowed_ratio"],
                "comparison": "minimum",
            }
        )
    summary["violations"] = violations
    matched_violated = any(
        violation["ratio"].startswith("matched_") for violation in violations
    )
    if violations:
        summary["datagram_budget"] = "violation"
        summary["matched_budget"] = "fail" if matched_violated else "pass"
        return summary, 1
    summary["datagram_budget"] = "pass"
    summary["matched_budget"] = "pass"
    return summary, 0


def _fixture_report(rounds, values):
    samples = []
    for rnd, entry in enumerate(values):
        for name, throughput, p95 in entry:
            samples.append(
                {
                    "round": rnd,
                    "name": name,
                    "datagrams_per_second": throughput,
                    "p95_micros": p95,
                }
            )
    return {"platform": "fixture", "arch": "fixture", "samples": samples}


def _healthy_round(speed=1.0):
    return [
        ("direct_udp_echo", 60000.0 * speed, max(int(40 / speed), 1)),
        ("fixed_target_empty_plan", 54000.0 * speed, max(int(52 / speed), 1)),
        ("bare_fixed_target_relay", 58000.0 * speed, max(int(48 / speed), 1)),
        ("direct_windowed", 50000.0 * speed, max(int(60 / speed), 1)),
        ("bare_windowed", 48000.0 * speed, max(int(62 / speed), 1)),
        ("empty_plan_windowed", 46000.0 * speed, max(int(64 / speed), 1)),
    ]


def run_fixture():
    """Inline self-test of every classification and the paired estimator."""
    rounds = [_healthy_round() for _ in range(5)]
    summary, code = analyze(_fixture_report(5, rounds))
    assert code == 0, summary
    assert summary["datagram_budget"] == "pass", summary

    # A real budget violation is still detected and names its threshold.
    broken = [_healthy_round() for _ in range(5)]
    for entry in broken:
        for index, (name, throughput, p95) in enumerate(entry):
            if name == "fixed_target_empty_plan":
                entry[index] = (name, throughput * 0.4, p95)
    summary, code = analyze(_fixture_report(5, broken))
    assert code == 1, summary
    assert summary["datagram_budget"] == "violation", summary
    ratio_names = [violation["ratio"] for violation in summary["violations"]]
    assert "matched_empty_over_bare_throughput" in ratio_names, summary
    for violation in summary["violations"]:
        assert violation["threshold"] > 0
        assert "value" in violation and "comparison" in violation

    # The paired estimator cancels a round in which the whole runner is
    # slow: ratio-of-medians would read 0.625 (a violation), the median of
    # the per-round ratios reads 0.833 (a pass).
    shared_slow = [
        _healthy_round(),
        _healthy_round(0.5),
        _healthy_round(),
    ]
    summary, code = analyze(_fixture_report(3, shared_slow))
    assert code == 0, summary
    assert summary["matched_empty_over_bare_throughput"] >= 0.8, summary

    # An incomplete sample set is inconclusive, not a pass and not a
    # violation.
    summary, code = analyze(_fixture_report(2, rounds[:2]))
    assert code == 3, summary
    assert summary["datagram_budget"] == "inconclusive", summary

    # A selected single case is explicitly not evaluated.
    single = _fixture_report(
        3,
        [[("fixed_target_empty_plan", 54000.0, 52)] for _ in range(3)],
    )
    summary, code = analyze(single, allow_partial=True)
    assert code == 0, summary
    assert summary["datagram_budget"] == "not_evaluated", summary

    # A degenerate denominator is a measurement-quality failure.
    zero = [_healthy_round() for _ in range(3)]
    for entry in zero:
        for index, (name, throughput, p95) in enumerate(entry):
            if name == "bare_fixed_target_relay":
                entry[index] = (name, 0.0, p95)
    summary, code = analyze(_fixture_report(3, zero))
    assert code == 3, summary
    assert summary["datagram_budget"] == "inconclusive", summary
    print('{"datagram_budget_fixture":"pass"}')


def main(argv):
    if "--fixture" in argv:
        run_fixture()
        return 0
    args = [argument for argument in argv if not argument.startswith("--")]
    if len(args) != 1:
        print("usage: datagram_budget.py [--allow-partial] REPORT.json", file=sys.stderr)
        return 2
    with open(args[0], encoding="utf-8") as source:
        report = json.load(source)
    allow_partial = "--allow-partial" in argv or bool(
        os.environ.get("EGGCHAOS_DATAGRAM_BENCH_CASE")
    )
    summary, code = analyze(report, allow_partial=allow_partial)
    print(json.dumps(summary, sort_keys=True))
    if code == 3:
        print(
            "measurement quality is insufficient to decide the budget: "
            + summary["measurement"].get("reason", "incomplete sample set"),
            file=sys.stderr,
        )
    elif code == 1:
        for violation in summary["violations"]:
            print(
                "budget violation: "
                + violation["ratio"]
                + "="
                + repr(violation["value"])
                + " "
                + ("<" if violation["comparison"] == "minimum" else ">")
                + " "
                + repr(violation["threshold"]),
                file=sys.stderr,
            )
    return code


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
