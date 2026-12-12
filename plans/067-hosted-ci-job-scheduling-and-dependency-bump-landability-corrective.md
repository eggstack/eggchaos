# M067 — Hosted CI Job Scheduling and Dependency-Bump Landability Corrective

Status: closed

Closure evidence: `plans/closure/M067-hosted-ci-job-scheduling-and-dependency-bump-landability-corrective-closure.md`.

Depends on: M062 closed; 2026-12-11 Dependabot landing observation on
`2835a44d5dc9c28f4d4cc49689e6d78dc87b18cf`
Role: hosted-workflow scheduling and dependency-bump landability corrective;
no runtime, protocol, or release-workflow change
Registration baseline: `2835a44d5dc9c28f4d4cc49689e6d78dc87b18cf` (`main`)
Observation evidence: hosted CI runs `48820962672`, `48820957412`,
`48820980972` (2026-12-11)

## Objective

1. Remove the hosted-CI job-scheduling pathology that made the 2026-12-11
   dependency landing take hours instead of minutes, by ensuring a
   superseded run cannot leave required check contexts permanently
   unsatisfied;
2. Make the required-status-check contract explicit and machine-checkable
   so a cancelled or skipped context is distinguishable from a passing one;
3. Make Dependabot's per-crate Cargo pull requests individually landable
   under the M059 lock-coherence guard, or make the grouped path that
   replaces them explicit and automatic;
4. Eliminate the duplicate CI-run fan-out created by the unqualified
   `push:` trigger, which currently duplicates every pull-request run;
5. Prove the result with the hosted workflow, the planning/dependency
   guards, and exact-head hosted CI.

M067 changes no Rust source, no manifest, no lockfile, no protocol, and no
release workflow. It changes the hosted CI workflow definition, the
Dependabot configuration, and the guard scripts that police them.

## Research baseline

At the registration baseline the following was established:

- `.github/workflows/ci.yml:8-10` triggers on both `push:` (no branch
  filter) and `pull_request:`. Every Dependabot branch therefore produced
  **two** full CI runs: a `push` run and a `pull_request` run. The
  observed runs were, for example, `48820980972` (`pull_request`) and
  `48820963264` (`push`) for the same head on the `#100` branch, and
  `48820968982` (`pull_request`) and `48820957412` (`push`) for the
  `#89` branch. `pull_request` is the run whose contexts feed the
  required-status-check contract, so the `push` run doubles hosted
  demand for no qualifying value;
- `.github/workflows/ci.yml:17` sets `timeout-minutes: 25` on the
  `check` job. GitHub's job timeout counts queue time, so a job that
  cannot be scheduled within 25 minutes is cancelled while queued. The
  observed cancelled macOS jobs (`150245537677`, `150245537682`) show
  `runner_name: ""`, `steps: []`, and a `completed_at` roughly 27
  minutes after `started_at`: they never received a runner at all;
- the `main-protection` ruleset (`27505299`) requires sixteen status
  contexts with `strict_required_status_checks_policy: true`, including
  every macOS leg, `performance-provenance`, `api-gate`, and a
  `review` context. A cancelled required context is therefore not a
  no-op: it blocks the merge and leaves `mergeStateStatus` at `BLOCKED`
  with no pending work, which is exactly the state observed on all three
  pull requests;
- the Free-plan macOS runner pool is small enough that three branches x
  two runs x several macOS legs overflows it, which is the mechanism
  behind the queued-then-cancelled jobs above;
- `.github/dependabot.yml:8-18` groups only the first-party Eggstack
  crates (`eggress-relay`, `eggfetch-core`, `eggserve-*`) under
  `eggstack-first-party` for the root Cargo workspace. Crates that the
  M059 guard treats as workspace-inherited but that are not in that group
  (`toml`, `bytes`, `sha2`, `http`, and others) still arrive as
  individual pull requests;
- `scripts/check_lock_coherence.py` requires that a crate declared in the
  root `[workspace.dependencies]` table resolves to the same version in
  the root lockfile and in each sibling lockfile that inherits it, with a
  per-sibling exemption for crates a sibling declares directly
  (`scripts/check_lock_coherence.py:114-167`). A Dependabot pull request
  that bumps one crate in one lockfile therefore cannot satisfy the guard
  on its own;
- the 2026-12-11 landing used exactly one consolidated lockfile-only pull
  request (`#101`, squash commit `5df92a3`) to clear the whole set,
  which is evidence that the grouped path works, but it was assembled by
  hand and is not the default Dependabot shape.

## Scope

### In scope

1. Scope the CI trigger so that pull-request validation is not duplicated:
   - restrict the unqualified `push:` trigger to the default branch, or
     otherwise ensure a branch that has an open pull request does not
     produce a second identical qualifying run;
   - keep `pull_request:` unqualified so forked and Dependabot branches
     are still validated;
   - do not change any job's identity, name, or required context.
2. Add workflow-level concurrency control so a superseded run on the same
   ref is cancelled rather than left to consume runner capacity until its
   timeout, while ensuring a cancelled superseded run cannot be mistaken
   for the qualifying run of that ref.
3. Make the required-status-check contract explicit and machine-checkable:
   - record the required context names and the ruleset id in the repository
     so the contract is reviewable in-tree rather than only in the
     GitHub settings UI;
   - add a stdlib-only guard that asserts the workflow still defines every
     required context and that the CI workflow triggers do not reintroduce
     a duplicate qualifying run;
   - wire the guard into `scripts/check.sh` and into an existing hosted
     job so removing either wiring still trips the other, following the
     M053/M055 precedent.
4. Make the Dependabot grouping match the M059 coherence contract:
   - extend the root Cargo `groups` so that crates the M059 guard treats
     as workspace-inherited are bumped together across the affected
     lockfiles in one pull request, rather than one pull request per crate;
   - keep the `open-pull-requests-limit` bounds and the weekly schedule;
   - do not add a group that would pin or freeze a crate, and do not change
     any manifest requirement.
5. Document the landing path for a dependency bump that still arrives
   ungrouped: the owner must either land a consolidated lockfile-only
   change or extend the group, and the audit drift must be cleared before
   the branch can satisfy the required checks.
6. Run the guards, the full local gate, and exact-head hosted CI.

### Non-goals

- no change to any job's `name`, so no required status context changes
  identity;
- no change to the ruleset itself, and no change to the required context
  list; the ruleset is owner-side configuration and M064 owns repository
  settings;
- no change to any Rust source, manifest, lockfile, protocol, fault
  semantic, or SDK contract;
- no change to the release workflow, its trigger, or its artifacts;
- no change to the M048 performance budget thresholds (M068 owns that);
- no new dependency in any Cargo workspace, and no `unsafe`;
- no attempt to raise the Free-plan runner quota or to buy capacity.

## Affected surfaces

Expected implementation surfaces:

- `.github/workflows/ci.yml` (trigger scoping, concurrency);
- `.github/dependabot.yml` (Cargo grouping that matches the M059
  coherence contract);
- a new stdlib-only guard script plus its shell regression test, wired
  into `scripts/check.sh` and into the `language-clients` CI job;
- `docs/control-plane.md` or a new section in `architecture/tooling-distribution.md`
  documenting the required-context contract and the dependency-bump
  landing path;
- `plans/registry.md`, this plan, the generated planning-state
  projections, and a closure record under `plans/closure/`.

## Ordered work packages

### WP1 — Freeze the required-context contract

1. Read the live ruleset `27505299` and record its required context list,
   the strict-policy flag, and the ruleset id in the repository.
2. Record the mapping from each required context to the workflow job that
   produces it.
3. Add the guard that asserts every required context is still produced by
   the workflow and that the triggers do not duplicate a qualifying run.

### WP2 — Fix trigger and concurrency

1. Scope the `push:` trigger so it no longer duplicates pull-request
   validation for the same ref.
2. Add workflow concurrency so superseded runs are cancelled promptly.
3. Verify that a pull request with a fresh head still produces exactly one
   qualifying run whose contexts are all reported.

### WP3 — Align Dependabot grouping with M059 coherence

1. Determine, from the root `[workspace.dependencies]` table and the
   M059 sibling exemptions, exactly which crates need to move together.
2. Extend the root Cargo `groups` accordingly, without freezing any
   crate and without changing the pull-request limits.
3. Prove the shape with the M059 guard: a grouped bump must satisfy
   `python3 scripts/check_lock_coherence.py --check` on its own.

### WP4 — Document the landing path

1. Document the required-context contract and the dependency-bump landing
   path in the repository documentation.
2. Document the difference between a cancelled required context and a
   passing one, and the correct operator response.

### WP5 — Qualification and closure

1. Run the new guard, its regression test, and the existing guard suite.
2. Run the full local gate.
3. Run exact-head hosted CI and confirm every required context is
   reported and satisfied.
4. Write the closure record and reconcile the registry.

## Invariants and failure semantics

- Every required status context keeps its exact current name; a context
  that disappears is a gate failure, never a silent relaxation.
- A cancelled or skipped required context is never reported as a pass, and
  the merge gate must stay closed while any required context is
  unsatisfied.
- A superseded run may be cancelled, but the qualifying run for a ref must
  always exist and must be the newest run for that ref.
- The M059 lock-coherence invariant is unchanged: a grouped dependency
  bump must satisfy the guard without a manual follow-up.
- No Cargo manifest, lockfile, Rust source, protocol, or release-workflow
  change.
- A guard that cannot read the live ruleset must fail closed in the
  in-tree check and record the ruleset id it was written against.

## Test commands

Workflow and dependency guards:

```sh
python3 scripts/check_ci_required_checks.py --check
sh scripts/tests/test_ci_required_checks.sh
python3 scripts/check_lock_coherence.py --check
python3 scripts/check_action_pins.py --check
python3 scripts/check_planning_state.py --check
sh scripts/tests/test_planning_state.sh
```

Full local gate:

```sh
RUST_TEST_THREADS=4 ./scripts/check.sh
```

Hosted verification:

```sh
gh api repos/eggstack/eggchaos/rulesets/27505299
gh run list --workflow CI --limit 10
```

## Acceptance criteria

1. The `push` trigger no longer produces a second qualifying CI run for a
   ref that has an open pull request, and pull-request validation still
   runs for forked and Dependabot branches.
2. A superseded run on a ref is cancelled by concurrency control rather
   than by timeout.
3. The required context list and the ruleset id are recorded in the
   repository, and a stdlib-only guard fails if a required context stops
   being produced or the duplicate trigger returns.
4. The guard is wired into both `scripts/check.sh` and a hosted job, and
   removing either wiring still trips the other.
5. Dependabot's root Cargo grouping covers every crate the M059 guard
   treats as workspace-inherited, and the documented landing path (a
   consolidated lockfile change applied to all four lockfiles) satisfies
   `check_lock_coherence.py --check`. Grouping alone cannot, because
   Dependabot updates one directory per pull request (implementation
   finding, 2026-12-12).
6. The documentation states the required-context contract and the
   dependency-bump landing path.
7. The full local gate and exact-head hosted CI are green, with no diff
   outside the listed surfaces and no Cargo, protocol, or release change.

## Stop conditions

- Stop if scoping the `push` trigger would change a required context's
  name or remove the qualifying run for any ref; keep the trigger change
  out and record the residual duplication.
- Stop if a required context cannot be produced without renaming it; a
  context rename is an owner-side ruleset change and belongs to M064.
- Stop if the new guard cannot be written stdlib-only and without network
  access for the in-tree check.
- Stop if the guard would require reading owner-only repository settings
  that the repository cannot verify; ship the in-tree recorded contract and
  record the limitation instead of inferring a pass.
- Stop if the Dependabot grouping would pin, freeze, or downgrade a crate.
- Do not close on workflow inspection alone; closure needs the hosted run
  showing every required context reported and the guard's negative tests.

## Closure evidence

The closure record under `plans/closure/` must include:

- the exact candidate SHA and exact hosted run ID;
- the live ruleset readback (required contexts, strict-policy flag) and
  the in-tree recorded contract;
- the guard's positive transcript and its negative transcripts for a
  missing required context and a reintroduced duplicate trigger;
- the before/after run listing showing one qualifying run per ref;
- the Dependabot grouping diff and the `check_lock_coherence.py --check`
  result;
- the documentation diff and the full-gate transcript;
- confirmation that no Cargo, Rust, protocol, or release-workflow change is
  present.

## Implementation record (2026-12-12, local)

Superseded by the closure record: exact-head hosted CI ran green on the
candidate (`1ea8f1c`, run `48930910601`) with every required context
reported and satisfied, so the guard's positive and negative transcripts are
joined by the hosted proof this record was waiting for.

### Delivered

- `.github/workflows/ci.yml`: `push` scoped to `branches: [main]`,
  unqualified `pull_request` kept, and a top-level concurrency group
  `ci-<workflow>-<ref>` with `cancel-in-progress: true`. No job name,
  matrix, timeout, or required context changed.
- `.github/required-checks.json`: the sixteen contexts of ruleset
  `27505299` recorded from the live readback, each mapped to its producing
  workflow and job, with the strict policy flag.
- `scripts/check_ci_required_checks.py`: stdlib-only guard. It expands
  `strategy.matrix` in declaration order, rejects unsupported
  `include`/`exclude` shapes instead of guessing, and fails closed on a
  missing job, a context no longer produced, an unqualified or non-`main`
  `push` beside `pull_request`, a missing or incomplete concurrency block,
  and a contract that stops recording the strict policy. `--fixture` pins
  six drift cases.
- Wiring: `scripts/tests/test_ci_required_checks.sh` in `scripts/check.sh`;
  bare `--check` in the `language-clients` job.
- `.github/dependabot.yml`: root Cargo group `workspace-inherited` covers
  the eighteen non-first-party `[workspace.dependencies]` crates at
  minor/patch scope, beside the existing `eggstack-first-party` group. The
  weekly schedule and open-PR limits are unchanged.
- `architecture/tooling-distribution.md` section 2 records the context
  contract, the cancelled-context operator response, and the
  dependency-bump landing path with the exact lockfile commands.

### Implementation finding: grouping cannot complete a cross-workspace bump

Measured against the real manifests and lockfiles, not assumed: bumping
`http` only in the root lockfile reports workspace-inherited drift against
`benchmarks/`, `fuzz/`, and `bindings/python-native/`; bumping
`bytes` only in the root lockfile still drifts in `python-native`, which
does not declare it directly. Dependabot updates one directory per pull
request, so no group shape can refresh the sibling lockfiles in the same
change.

Acceptance criterion 5 is therefore restated: the group covers every
workspace-inherited crate, and the landing path that satisfies
`check_lock_coherence.py --check` is the consolidated lockfile change
(2026-12-11 `#101` is the worked example). The limitation is recorded here
and in the documentation rather than papered over; repository-side automation
would need a write-capable Dependabot workflow and is out of this plan's
least-privilege scope.

### Local evidence

- `python3 scripts/check_ci_required_checks.py --check`: pass; fixture with
  six negative cases: pass.
- `sh scripts/tests/test_ci_required_checks.sh`: pass (real tree, ruleset
  identity, negative drift cases, dual wiring).
- `.github/dependabot.yml` parses as YAML; the guard ignores it by design.
- No Rust, manifest, lockfile, protocol, or release-workflow diff.

Closure still requires the hosted candidate run with every required context
reported, and the live-ruleset readback at that commit.

## Follow-on rules

M067 activates no successor. M068 is independently ready. Any future
ruleset change (context list, required reviewers, tag rules) remains an
owner-side action and belongs to M064. M066 is independently ready and
depends on nothing in this plan.
