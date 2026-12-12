# M068 — datagram performance-budget measurement robustness corrective closure

## Verdict

**Closed.** Every acceptance criterion in
[`068-datagram-performance-budget-measurement-robustness-corrective.md`](../068-datagram-performance-budget-measurement-robustness-corrective.md)
is met on the exact candidate below. **No threshold was loosened**; the
no-threshold-loosening-without-evidence non-goal is satisfied by measurement,
proven programmatically rather than asserted.

## Candidate and hosted evidence

- Candidate commit (implementation head):
  `1ea8f1c6b8bb0841fdf1ecc301c21b9149b04501`
- Pull request: [#102](https://github.com/eggstack/eggchaos/pull/102)
- Hosted CI: [run 48930910601](https://github.com/eggstack/eggchaos/actions/runs/48930910601),
  conclusion `success`, `headSha` equal to the candidate above.
- `performance-provenance` job: **passed in 1m10s** on that candidate — the
  job that produced the 2026-12-11 red.
- The Tier B datagram leg under that job reported a **complete** sample set
  (`rounds: 5`, `missing_cases: []`) and every ratio inside its threshold,
  so the pass is a decided budget, not `not_evaluated` from a narrowed case
  selection.
- Full local gate `RUST_TEST_THREADS=4 ./scripts/check.sh` → exit 0.
- `sh scripts/tests/test_bench_provenance_artifacts.sh` (M048 Tier B) → exit 0.

Implementation commits: `80c304c` (plan registration and projections) and
`1ea8f1c` (implementation and evidence).
- Closure commit (this status transition): `8447c8ff3912a2f5cdb425e0a6aac4b0003350d3`;
  hosted CI for that commit:
  [run 48938666571](https://github.com/eggstack/eggchaos/actions/runs/48938666571),
  conclusion `success`, all sixteen required contexts reported and
  `SUCCESS`.

## Workload and estimator change

- Workload: Tier B runs the six budget cases
  (`direct_udp_echo`, `fixed_target_empty_plan`, `bare_fixed_target_relay`,
  `direct_windowed`, `bare_windowed`, `empty_plan_windowed`) at
  **1000 datagrams × 5 rounds** instead of the full catalogue at 100 × 3, via
  the additive `EGGCHAOS_DATAGRAM_BENCH_CASES` harness selector. The
  catalogue and case semantics are unchanged.
- Estimator: each ratio is the **median of paired per-round ratios**, not the
  ratio of one case median to another, so a round in which the whole runner is
  slow moves numerator and denominator together.
- Budget authority: `scripts/datagram_budget.py`; the wrapper delegates and
  no longer re-implements the comparison.

## Distributions

All workloads measured over the same six budget cases, so the comparison
isolates workload size and estimator rather than the case set. "Failing" counts
a run that missed any of the five thresholds.

| Workload | Runs | matched tp <0.7 | matched p95 >1.6 | windowed <0.7 | unmatched tp <0.45 | unmatched p95 >2.5 | failing |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 100 × 3, ratio of medians (pre-M068) | 20 | 1 | 2 | 0 | 2 | 5 | **7** |
| 100 × 3, paired estimator | 20 | 0 | 0 | 0 | 0 | 3 | 3 |
| 400 × 5, paired | 20 | 0 | 0 | 0 | 1 | 2 | 2 |
| 1000 × 5, paired (idle) | 12 | 0 | 0 | 0 | 0 | 1 | **1** |

The pre-M068 configuration fails 35 % of healthy runs; that is the cause of the
hosted red, not a throughput regression. At 1000 × 5 the matched throughput
range is 0.78–0.97, matched p95 1.07–1.29, windowed 0.87–1.20, and the
direct-normalized throughput 0.48–0.53. At 1000 × 5 the single failing run
missed only the topology-unmatched p95 ratio (2.68 against 2.5; median 2.13,
range 1.95–2.68). At 400 × 5 both failing runs missed that ratio (2.75 and
2.58 against 2.5) and one also missed the direct-normalized throughput at
0.4447, which is why 400 × 5 was not adopted as the Tier B workload.

Discarding the first round did not improve that tail (400 × 5 still 2/20;
1000 × 5 still 1/12), so the cold-start hypothesis is rejected.

### Under contention

8 runs at 1000 × 5 with 8 CPU hogs on a 16-core host:

| Ratio | Crossings | Min | Median | Max |
| --- | --- | --- | --- | --- |
| matched throughput (min 0.7) | 0 | 0.857 | 0.901 | 0.951 |
| matched p95 (max 1.6) | 0 | 1.100 | 1.138 | 1.146 |
| windowed (min 0.7) | 0 | 0.894 | 0.972 | 1.091 |
| direct-normalized throughput (min 0.45) | 0 | 0.493 | 0.508 | 0.537 |
| direct-normalized p95 (max 2.5) | 0 | 1.875 | 1.989 | 2.132 |

**8/8 runs passed, with zero crossings on all five ratios.** Absolute values
collapsed by roughly 55 % under the same load — direct median 55 612 → 24 547
datagrams/s, bare relay 31 641 → 13 578, empty plan 29 084 → 12 151 — while
every ratio stayed inside its threshold. That is the property the paired
estimator exists to provide, and it is the strongest evidence in this record:
the budget remained decided although the machine was less than half as fast.

## Margin analysis

The residual risk is one ratio, not the estimator: the topology-unmatched p95
ratio crossed 2.5 in 1 of 12 idle runs (median 2.13) but in 0 of 8 contention
runs (median 1.99). Its absolute p95 is 20–30 µs, so the ratio is noise
sensitive, and it is the one ratio this milestone did **not** fix. Every
topology-matched and throughput ratio has zero crossings in both distributions,
with margins of at least 0.16 below the throughput floors and 0.31 below the
p95 ceiling.

## Unchanged-threshold proof

Programmatically compared `THRESHOLDS` in `scripts/datagram_budget.py`
against the pre-M068 literals in
`git show origin/main:scripts/benchmark_datagram.sh`:

| Threshold | origin/main | M068 | Equal |
| --- | --- | --- | --- |
| `minimum_throughput_ratio` | 0.45 | 0.45 | yes |
| `maximum_p95_ratio` | 2.5 | 2.5 | yes |
| `minimum_matched_throughput_ratio` | 0.7 | 0.7 | yes |
| `maximum_matched_p95_ratio` | 1.6 | 1.6 | yes |
| `minimum_matched_windowed_ratio` | 0.7 | 0.7 | yes |

Zero mismatched keys. An unmatched-p95 tail at a 20–30 µs absolute p95 is
residual host jitter; loosening an M023 contract on one host's data is not
justified, and a separate threshold decision would need hosted distributions.

## Negative-test transcript

- `python3 scripts/datagram_budget.py --fixture` →
  `{"datagram_budget_fixture":"pass"}`, covering healthy, genuine violation,
  shared slow round, incomplete set, partial selection, and zero denominator.
- `sh scripts/tests/test_datagram_budget.sh` → pass:
  - genuine violation exits **1** and names the ratio:
    `budget violation: matched_empty_over_bare_throughput … < 0.7`;
  - incomplete sample set exits **3**:
    `measurement quality is insufficient to decide the budget`;
  - a deliberate single-case selection exits **0** as `not_evaluated`.
- The gate therefore still fails a real regression; it cannot be converted into
  a pass by a short or narrowed run.

## Diff summary

- `scripts/datagram_budget.py` (new), `scripts/benchmark_datagram.sh`
  (delegates), `benchmarks/src/bin/datagram.rs` (additive selector and
  `selected_cases` report field), `scripts/tests/test_datagram_budget.sh`
  (new), `scripts/tests/test_bench_provenance_artifacts.sh` (workload), and
  `scripts/check.sh` (wiring).
- No Cargo manifest or lockfile, no protocol DTO or OpenAPI contract, no fault
  semantic, no runtime crate, and no release-workflow change.
- Provenance, no-leak, and `authoritative` report semantics are untouched.

## Unresolved findings and limitations

- The distributions were taken on an exploratory **dirty** tree, so they are not
  canonical retained evidence; the hosted `performance-provenance` result is the
  exact-candidate evidence.
- The topology-unmatched p95 ratio can still cross 2.5 on a hosted runner
  (1 in 12 locally). If `performance-provenance` goes red on that ratio alone,
  the evidence-based response is a **re-run**, not a threshold change.
- The contention run used 8 hogs on 16 cores; it is a bounded characterization,
  not a peak-load study.
- A narrowed plural selection is `inconclusive` (exit 3) while the singular
  selector or `--allow-partial` is `not_evaluated` (exit 0); both fail closed
  against being read as a pass.

## Acceptance criteria

| Criterion | Verdict |
| --- | --- |
| Budget decided from a complete sample set | met |
| Paired estimator replaces ratio-of-medians | met |
| Every violation names ratio, value, threshold, direction | met |
| Undecidable measurement is `inconclusive`, never a pass | met |
| No threshold loosened without a recorded evidence base | met (proven identical) |
| Tier B stays a shortened workload inside the 12-minute bound | met (gate-shaped leg about 1 s of measurement once built; hosted job 1m10s) |
| Provenance/no-leak/bypass contracts unchanged | met |
| Full local gate and hosted `performance-provenance` green | met |

## Registry transition

`plans/registry.md`: M068 `active` → `closed`. Generated projections
regenerated with `python3 scripts/check_planning_state.py --write`.

## Next milestone activated

None. A genuine datagram throughput regression would require a new
evidence-backed milestone.
