# M068 — Datagram Performance Budget Measurement Robustness Corrective

Status: closed

Closure evidence: `plans/closure/M068-datagram-performance-budget-measurement-robustness-corrective-closure.md`.

Depends on: M062 closed; 2026-12-11 hosted CI observation on `2835a44d5dc9c28f4d4cc49689e6d78dc87b18cf`
Role: performance-measurement robustness corrective for the M048 Tier B
datagram budget gate; no threshold loosening without new evidence
Registration baseline: `2835a44d5dc9c28f4d4cc49689e6d78dc87b18cf` (`main`)
Observation evidence: hosted CI run `48820962672`, job
`performance-provenance` (job `150109345606`), failed at
2026-12-11T16:17:51Z; the same job passed on run `48815273853` for
`main`

## Objective

1. Determine whether the observed M048 Tier B datagram budget failure is
   hosted-runner measurement noise or a real throughput regression, and
   record the answer with evidence;
2. Make the budget gate's measurement robust enough that a healthy
   candidate is not failed by an unrelated runner condition, without
   weakening the gate's ability to catch a real regression;
3. Keep the budget's *thresholds* unchanged unless new evidence proves the
   current thresholds are wrong, and never relax a threshold merely to
   make a failing run pass;
4. Ensure the gate reports a measurement-quality failure distinctly from a
   genuine budget violation, so an operator can tell the two apart;
5. Prove the result with repeated local runs, repeated hosted runs, and
   exact-head hosted CI.

M068 is a measurement-correctness milestone. It does not optimize the
datagram path, does not change any fault semantic, and does not change the
documented budget values on the strength of one noisy run.

## Research baseline

At the registration baseline the following was established:

- The Tier B gate is `sh scripts/tests/test_bench_provenance_artifacts.sh`
  (`.github/workflows/ci.yml:60-82`), and it runs the datagram workload
  through the canonical wrapper with deliberately shortened knobs:
  `EGGCHAOS_DATAGRAM_BENCH_DATAGRAMS=100` and
  `EGGCHAOS_DATAGRAM_BENCH_ROUNDS=3`
  (`scripts/tests/test_bench_provenance_artifacts.sh:96-99`). The
  script's own header notes that "multiple rounds reduce sensitivity to
  hosted-runner timing noise", so three rounds is the intended noise
  mitigation;
- the budget is computed and enforced in `scripts/benchmark_datagram.sh`:
  the topology-matched ratios are `matched_throughput = proxied / bare`,
  `matched_p95 = proxy_p95 / max(bare_p95, 1)`, and
  `matched_windowed = empty_win / bare_win`
  (`scripts/benchmark_datagram.sh:97-104`), and the thresholds are
  `minimum_matched_throughput_ratio: 0.7`,
  `maximum_matched_p95_ratio: 1.6`, and
  `minimum_matched_windowed_ratio: 0.7`, alongside
  `minimum_throughput_ratio: 0.45` and `maximum_p95_ratio: 2.5`
  (`scripts/benchmark_datagram.sh:126-133`);
- the observed failing run produced `matched_empty_over_bare_throughput:
  0.5973` against the `0.7` floor and `matched_empty_over_bare_p95:
  1.8966` against the `1.6` ceiling, with
  `matched_windowed_empty_over_bare: 0.8503` passing and the
  topology-unmatched ratios (`empty_plan_throughput_ratio: 0.7739`,
  `p95_latency_ratio: 1.1458`) passing
  (`scripts/tests/test_bench_provenance_artifacts.sh:99`, which fails with
  "wrapped short datagram run failed (budget or harness)");
- the same job passed for `main` on hosted run `48815273853`, and the
  failed job passed on rerun on the same pull-request head. A threshold
  violation that appears and disappears on identical code is a measurement
  property, not yet a regression;
- the failed run's absolute numbers were themselves low: the bare relay
  median was `35419.04` datagrams/s while the empty-plan median was
  `21154.63`, and the bare relay p95 was `29` us. A matched ratio
  computed from a small absolute difference between two noisy measurements
  is exactly the shape that flips sign under runner load;
- the datagram sample set is a median over rounds
  (`scripts/benchmark_datagram.sh:91-99`), so a single slow round moves
  the result only if it shifts the median, but with three rounds the median
  is sensitive to the middle sample;
- the job is bounded at `timeout-minutes: 12` (`ci.yml:67`), deliberately
  below the 25-minute `check` bound, so any increase in rounds or
  datagram count must stay inside that bound.

## Scope

### In scope

1. Characterize the measurement:
   - run the Tier B datagram workload repeatedly on an idle local runner
     and record the distribution of `matched_empty_over_bare_throughput`,
     `matched_empty_over_bare_p95`, and
     `matched_windowed_empty_over_bare`;
   - repeat the same workload under artificial CPU contention and record
     how the distribution moves relative to the thresholds;
   - determine the minimum round count and workload size at which the
     matched ratios separate reliably from the thresholds, subject to the
     12-minute job bound;
   - record the absolute values alongside the ratios so a genuine
     regression is distinguishable from a noisy denominator.
2. Make the gate's measurement robust:
   - increase the round count and/or the datagram count, and/or use a
     more robust estimator than a three-sample median, so long as the
     workload still completes inside the 12-minute bound and the
     documented "shortened workload" contract is preserved;
   - if the noise source is identifiable (for example a cold-start first
     round, or CPU steal on the shared runner), exclude or amortize it
     explicitly and document the choice.
3. Distinguish failure classes:
   - make the gate report a measurement-quality failure (for example a
     workload that did not complete, or a sample set too small or too
     dispersed to decide) distinctly from a genuine budget violation;
   - keep the exit-code contract: a budget violation still fails the job
     with nonzero exit, and the failure message still names the violating
     ratio and threshold.
4. Keep the thresholds unchanged unless WP1 produces new evidence that a
   specific threshold is wrong for the pinned topology, in which case
   record that evidence, the reasoning, and the before/after values
   explicitly.
5. Prove the result with repeated local runs, repeated hosted runs, and
   exact-head hosted CI.

### Non-goals

- no threshold is loosened because a run failed; any threshold change
  requires the WP1 evidence record;
- no change to the datagram runtime's performance characteristics, the
  fault engine, the fault semantics, or the evidence counters;
- no change to the benchmark crate's case set, the provenance schema, the
  `candidate_sha`/`head_sha` contract, or the authoritative-provenance
  rule;
- no removal or bypass of the Tier B gate, and no change to
  `scripts/tests/test_bench_provenance_artifacts.sh`'s provenance,
  no-leak, or bypass assertions;
- no change to `Cargo.lock` files or dependency versions;
- no change to the `check` job bound, the CI trigger, or the ruleset;
- no wall-clock assertion becomes the sole evidence for anything.

## Affected surfaces

Expected implementation surfaces:

- `scripts/benchmark_datagram.sh` (measurement robustness, failure
  classification);
- `scripts/tests/test_bench_provenance_artifacts.sh` (workload knobs and
  the assertion that the gate still fails a genuine violation);
- `benchmarks/` only if the sample set or estimator requires a change
  there rather than in the wrapper;
- `architecture/verification-qualification.md` (the recorded measurement
  method and its bounds);
- `plans/registry.md`, this plan, the generated planning-state
  projections, and a closure record under `plans/closure/`.

## Ordered work packages

### WP1 — Characterize the noise

1. Run the current Tier B datagram workload at least 20 times locally on
   an otherwise idle runner and record every matched ratio.
2. Repeat under contention and record the spread.
3. Identify whether the failing configuration (three rounds, 100
   datagrams) can produce a ratio below `0.7` or above `1.6` on healthy
   code, and how far the healthy distribution sits from the thresholds.

### WP2 — Harden the measurement

1. Select the workload and estimator that separate healthy code from a
   real regression with margin, within the 12-minute bound.
2. Implement it in the wrapper, keeping the canonical-wrapper and
   provenance contracts intact.
3. Record the before/after measurement distributions.

### WP3 — Classify failures

1. Make a measurement-quality failure distinguishable from a budget
   violation in the output and the exit code.
2. Add a regression assertion that a deliberately broken measurement still
   fails the gate, so the gate is proven to retain its detection power.

### WP4 — Qualification and closure

1. Run the Tier B script repeatedly locally.
2. Run the full local gate.
3. Run exact-head hosted CI, including the `performance-provenance` job,
   and confirm it is green on the candidate.
4. Write the closure record and reconcile the registry.

## Invariants and failure semantics

- A genuine budget violation still fails the gate with nonzero exit and
  names the violating ratio and its threshold.
- The provenance contract is unchanged: `candidate_sha ==
  provenance.head_sha == HEAD`, `authoritative` is true exactly for a
  clean source-relevant tree, and no absolute path or secret leaks into a
  retained artifact.
- The "shortened workload" contract is preserved: the gate still runs a
  shortened, time-bounded workload, never the full release benchmark.
- The gate still completes inside the 12-minute job bound.
- The measured ratios are reported with their absolute values, so a ratio
  derived from a degenerate denominator is visible.
- No fault semantic, protocol, lockfile, or threshold value changes
  without the WP1 evidence record.
- A measurement-quality failure is never silently converted into a pass.

## Test commands

Tier B artifacts and budget gate:

```sh
sh scripts/tests/test_bench_provenance_artifacts.sh
sh scripts/benchmark_datagram.sh
```

Repeated local measurement:

```sh
for i in $(seq 1 20); do
  EGGCHAOS_DATAGRAM_BENCH_DATAGRAMS=100 EGGCHAOS_DATAGRAM_BENCH_ROUNDS=3 \
    sh scripts/benchmark_datagram.sh || echo "run $i: budget failed"
done
```

Cheap provenance guard:

```sh
sh scripts/tests/test_bench_provenance.sh
```

Full local gate:

```sh
RUST_TEST_THREADS=4 ./scripts/check.sh
```

Planning and sign-off guards:

```sh
python3 scripts/check_planning_state.py --check
sh scripts/tests/test_planning_state.sh
git diff --check
```

## Acceptance criteria

1. The distribution of the matched ratios on healthy code is recorded for
   the current and the proposed workload, and the failing configuration is
   shown either to be safe or to be the cause.
2. The gate's workload and estimator are selected with recorded margin
   from the thresholds and still complete inside the 12-minute bound.
3. A measurement-quality failure is distinguishable from a genuine budget
   violation in the output and the exit code, and the gate still fails a
   deliberately broken measurement.
4. Every threshold value is unchanged, or a changed value carries an
   explicit WP1 evidence record with the reasoning and the before/after
   values.
5. The provenance, no-leak, and bypass assertions in the Tier B script are
   unchanged and pass.
6. The full local gate and exact-head hosted CI are green, including the
   `performance-provenance` job, with no diff outside the listed surfaces
   and no Cargo, protocol, or fault-semantic change.

## Stop conditions

- Stop if the only way to make the gate green is to relax a threshold
  without new evidence; record the residual noise and keep the gate
  failing, and register the threshold question separately.
- Stop if the hardened workload cannot complete inside the 12-minute job
  bound; keep the gate's contract intact and record the bound as the
  limiting factor.
- Stop if hardening the measurement would change the provenance schema,
  the `candidate_sha`/`head_sha` contract, or the authoritative rule.
- Stop if the fix requires a datagram runtime change; that is a
  performance-optimization milestone, not a measurement one.
- Stop if a wall-clock assertion would become the sole evidence for a
  budget decision.
- Do not close on one green run; closure needs the recorded
  distributions, the negative test, and the hosted run.

## Closure evidence

The closure record under `plans/closure/` must include:

- the exact candidate SHA and exact hosted run ID;
- the before/after measurement distributions for the matched ratios, with
  absolute values, on an idle runner and under contention;
- the workload and estimator change with the margin analysis against the
  thresholds;
- the negative-test transcript proving the gate still fails a genuine
  budget violation;
- the unchanged-threshold proof, or the explicit evidence record for any
  changed threshold;
- the full-gate transcript and the hosted `performance-provenance` result;
- the diff summary proving no Cargo, protocol, or fault-semantic change.

## Implementation record (2026-12-12, local)

Superseded by the closure record: exact-head hosted CI ran green on the
candidate (`1ea8f1c`, run `48930910601`), including `performance-provenance`
in 1m10s with a complete five-round sample set, so the exploratory dirt
window is supplied by the closure record's contention distribution and the
hosted result rather than left open.

### Delivered

- `scripts/datagram_budget.py`: the budget authority. Ratios are the median
  of paired per-round ratios; every violation carries its ratio name, value,
  threshold, and direction; fewer than three rounds, a missing case or round,
  or a degenerate denominator is `inconclusive` (exit 3); an explicit
  single-case selection is `not_evaluated` (exit 0). Every threshold is the
  pre-M068 value.
- `scripts/benchmark_datagram.sh` delegates the decision instead of
  re-implementing the comparison. Provenance, no-leak, and `authoritative`
  semantics are unchanged.
- `benchmarks/src/bin/datagram.rs`: additive
  `EGGCHAOS_DATAGRAM_BENCH_CASES` selector and a `selected_cases` report
  field. The case catalogue and case semantics are unchanged.
- M048 Tier B runs only the six budget cases at 1000 datagrams x 5 rounds,
  still a shortened workload and well inside the 12-minute job bound: the
  gate-shaped leg reports `rounds: 5` with no missing case in about 1 s of
  measurement time once the release binary is built, against about 165 s for
  the full-catalogue 100 x 3 run on the measurement host.
- `scripts/tests/test_datagram_budget.sh` (fixture, single authority,
  shortened workload, exit-code contract, wiring) runs in `scripts/check.sh`.
- `architecture/verification-qualification.md` records the method and the
  distributions.

### Recorded distributions (16-core Linux, exploratory dirty tree)

All three workloads were measured over the six budget cases, so the
comparison isolates workload size and estimator rather than the case set.
"Failing runs" counts a run that missed any of the five thresholds.

| Workload | Runs | matched tp <0.7 | matched p95 >1.6 | windowed <0.7 | unmatched tp <0.45 | unmatched p95 >2.5 | failing runs |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 100 x 3, ratio of medians (pre-M068) | 20 | 1 | 2 | 0 | 2 | 5 | 7 |
| 100 x 3, paired estimator | 20 | 0 | 0 | 0 | 0 | 3 | 3 |
| 400 x 5, paired | 20 | 0 | 0 | 0 | 1 | 2 | 2 |
| 1000 x 5, paired | 12 | 0 | 0 | 0 | 0 | 1 | 1 |

The pre-M068 configuration fails 35% of healthy runs; it is the cause of the
hosted red, not a throughput regression. At 1000 x 5 the matched throughput
range is 0.78-0.97, matched p95 1.07-1.29, windowed 0.87-1.20, and the
direct-normalized throughput 0.48-0.53, and its single failing run missed
only the topology-unmatched p95 ratio (2.68 against 2.5; median 2.13, range
1.95-2.68). At 400 x 5 both failing runs missed that ratio (2.75 and
2.58 against 2.5) and one also missed the direct-normalized throughput at
0.4447, which is why 400 x 5 was not adopted as the Tier B workload.

Discarding the first round did not improve that tail (400 x 5 still 2/20;
1000 x 5 still 1/12), so the cold-start hypothesis is rejected and recorded
as such. No threshold was changed: the unmatched-p95 tail is residual host
jitter at a 20-30 us absolute p95, it is not the ratio that failed in hosted
CI, and loosening an M023 contract on one host's data is not justified. A
separate threshold decision, if wanted, needs hosted distributions.

### Local evidence

- `python3 scripts/datagram_budget.py --fixture`: pass.
- `sh scripts/tests/test_datagram_budget.sh`: pass (pass 0, violation 1 with
  the ratio named, inconclusive 3).
- `sh scripts/tests/test_bench_provenance_artifacts.sh` (M048 Tier B): pass,
  with the datagram leg reporting a complete five-round sample set and every
  ratio inside its threshold.
- 52 measured runs across the three workloads above.
- Thresholds unchanged; no runtime, protocol, or fault-semantic diff.

Closure still requires the hosted `performance-provenance` run on the exact
candidate.

## Follow-on rules

M068 activates no successor. A genuine datagram throughput regression
found during the characterization must be registered as a separate
performance milestone, not folded into this measurement correction. M066
and M067 are independently ready and depend on nothing in this plan.
