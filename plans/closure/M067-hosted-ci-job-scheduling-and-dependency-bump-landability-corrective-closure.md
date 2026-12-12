# M067 — hosted CI job scheduling and dependency-bump landability corrective closure

## Verdict

**Closed.** Every acceptance criterion in
[`067-hosted-ci-job-scheduling-and-dependency-bump-landability-corrective.md`](../067-hosted-ci-job-scheduling-and-dependency-bump-landability-corrective.md)
is met on the exact candidate below, including the hosted candidate run that
proves every required context is reported and satisfied.

## Candidate and hosted evidence

- Candidate commit (implementation head):
  `1ea8f1c6b8bb0841fdf1ecc301c21b9149b04501`
- Pull request: [#102](https://github.com/eggstack/eggchaos/pull/102)
- Hosted CI: [run 48930910601](https://github.com/eggstack/eggchaos/actions/runs/48930910601),
  conclusion `success`, `headSha` equal to the candidate above.
- Dependency review: [run 48930910583](https://github.com/eggstack/eggchaos/actions/runs/48930910583), success.
- CodeQL: workflow run `48930910674` (pull-request), success.

Implementation commits: `80c304c` (plan registration and projections) and
`1ea8f1c` (implementation and evidence).
- Closure commit (this status transition): `8447c8ff3912a2f5cdb425e0a6aac4b0003350d3`;
  hosted CI for that commit:
  [run 48938666571](https://github.com/eggstack/eggchaos/actions/runs/48938666571),
  conclusion `success`, all sixteen required contexts reported and
  `SUCCESS`.

## Live ruleset readback and in-tree contract

Read on 2026-12-12 with
`gh api repos/eggstack/eggchaos/rulesets/27505299`:

- name `main-protection`, id `27505299`, target `branch`,
  enforcement `active`;
- `strict_required_status_checks_policy: true`;
- sixteen `required_status_checks` contexts: 3 × `check (<os>)`,
  `performance-provenance`, `api-gate`, 2 × `python-native (<os>, 3.12)`,
  8 × `language-clients (<os>, <py>, <node>)`, and `review`.

Compared programmatically against `.github/required-checks.json`: 16 live
contexts against 16 recorded contexts, sorted-equal, strict policy `True` on
both sides. The ruleset remains owner-side configuration (M064); the guard
records the contract rather than inferring a pass from settings a hosted job
cannot read.

## Guard transcripts

Positive, on the real tree:

- `python3 scripts/check_ci_required_checks.py --check` → `{"ci_required_checks":"pass"}`
- `python3 scripts/check_ci_required_checks.py --fixture` → `{"ci_required_checks_fixture":"pass"}`
- `sh scripts/tests/test_ci_required_checks.sh` → pass (real tree, ruleset
  identity and strict-policy assertions, dual wiring)

Negative, on disposable trees (all rejected, none accepted):

| Injected drift | Guard verdict |
| --- | --- |
| producing job renamed (`check` → `checks`) | rejected: `ci.yml: job 'check' no longer exists` |
| `push` unqualified beside `pull_request` | rejected: `unqualified push duplicates pull-request validation and doubles hosted runner demand`; `push must be scoped to exactly ['main'], got None` |
| top-level `concurrency` removed | rejected: `ci.yml: missing top-level concurrency block` |
| push widened to `[main, develop]` | rejected: `push must be scoped to exactly ['main'], got ['main', 'develop']` |
| `cancel-in-progress: false` | rejected: `concurrency must set cancel-in-progress: true` |
| one matrix value changed | rejected: `job 'check' no longer produces context 'check (ubuntu-latest)' (produces: check (macos-latest), check (ubuntu-22.04), check (windows-latest))` |
| strict policy dropped in the contract | rejected: `.github/required-checks.json: strict policy must be recorded as true` |

## Before/after run listing (one qualifying run per ref)

- *After, direct push*: pushing `1ea8f1c` to the branch produced **zero**
  `CI` runs (`gh run list --branch` returned none before the pull request
  existed), because `push` is scoped to `main`. An unqualified `push`
  would have produced a second full run per ref that feeds no required context.
- *After, pull request*: exactly **one** `CI` run exists for the ref —
  `48930910601`, event `pull_request`, `headSha` `1ea8f1c`, success.
- *Before*: the 2026-12-11 observation recorded a duplicate qualifying run
  per ref from the unqualified `push` trigger, and queue-time cancellation of
  macOS legs (`runner_name: ""`, empty `steps`) that left required contexts
  unsatisfied.
- No `check` job was cancelled by queue timeout on this candidate: the three
  `check` legs completed in 4m10s–4m44s, and `api-gate` and
  `CodeQL (rust)` in about 9m, well inside `timeout-minutes: 25`.

Operator response recorded in the documentation: a cancelled required context
is never a pass; re-run the job or push a new head, and leave the merge gate
closed while any required context is unsatisfied.

## Dependabot grouping and lock coherence

- `.github/dependabot.yml` adds the root Cargo group
  `workspace-inherited`, covering all eighteen non-first-party
  `[workspace.dependencies]` entries at minor/patch scope. Verified against
  the manifest: 22 declared entries, 3 first-party
  (`eggfetch-core`, `eggserve-primitives`, `eggserve-server`), 19 remaining,
  of which `egress-relay` is a key whose `package` is `eggress-relay` and is
  already covered by the existing `eggstack-first-party` group — so the new
  group covers the intended 18 with no gap and no duplicate. The weekly
  schedule, `open-pull-requests-limit: 5`, and the major-migration exclusion
  are unchanged.
- `python3 scripts/check_lock_coherence.py --check` → `{"lock_coherence":"pass"}`.

**Recorded implementation finding.** Grouping alone cannot complete a
cross-workspace bump. Dependabot updates one directory per pull request while
the M059 guard compares four lockfiles, so a root-only `http` bump reports
workspace-inherited drift against `benchmarks/`, `fuzz/`, and
`bindings/python-native/`, and a root-only `bytes` bump still drifts in
`python-native`. Acceptance criterion 5 is restated accordingly: the group
covers every workspace-inherited crate, and the landing path that satisfies the
guard is a consolidated lockfile change (2026-12-11 `#101` is the worked
example). Repository-side automation would need a write-capable Dependabot
workflow and is outside this plan's least-privilege scope.

## Documentation and full gate

- `architecture/tooling-distribution.md` §2 records the sixteen-context
  contract, the cancelled-context operator response, and the dependency-bump
  landing path with the exact `cargo update … --precise` commands.
- `RUST_TEST_THREADS=4 ./scripts/check.sh` → exit 0, including the new
  `test_ci_required_checks.sh` guard and the independent `language-clients`
  wiring.

## Diff summary and scope confirmation

M067's own file set is `.github/workflows/ci.yml`, `.github/required-checks.json`,
`.github/dependabot.yml`, `scripts/check_ci_required_checks.py`,
`scripts/tests/test_ci_required_checks.sh`, `scripts/check.sh`, and
`architecture/tooling-distribution.md`. None is a Cargo manifest, a lockfile, a
Rust source file, a protocol DTO, or `release.yml`:

- no Cargo manifest or lockfile is modified anywhere in the branch diff;
- no protocol/`NATIVE_OPERATIONS` or OpenAPI change;
- no `release.yml` change;
- the branch's two Rust files
  (`crates/eggchaos-server/src/runtime/datagram/tests.rs` and
  `benchmarks/src/bin/datagram.rs`) belong to M066 and M068, not to M067.

## Unresolved findings and limitations

- The ruleset is owner-side configuration. The guard proves `ci.yml` still
  produces every recorded context; it cannot detect a ruleset edit made on
  GitHub. After any ruleset change the readback must be re-run and
  `.github/required-checks.json` updated in the same change.
- `cancel-in-progress: true` cancels superseded runs by design; the trade is
  that a cancelled required context blocks the merge until re-run.
- This milestone changes no Rust code and no dependency, so it adds no runtime
  or performance evidence of its own.

## Acceptance criteria

| Criterion | Verdict |
| --- | --- |
| `push` scoped, unqualified `pull_request` kept | met |
| Superseded runs cancelled on the same ref | met |
| Required-context contract recorded and guarded | met (16/16 identical, 7 negative cases rejected) |
| Guard wired into `check.sh` and a hosted job | met (both wirings present and independent) |
| Workspace-inherited Cargo group; landing path documented | met, with criterion restated per the recorded finding |
| Documentation states the contract and landing path | met |
| Full local gate and exact-head hosted CI green | met (gate exit 0; run `48930910601`) |
| No Cargo, Rust, protocol, or release-workflow change | met (scoped to M067's own files) |

## Registry transition

`plans/registry.md`: M067 `active` → `closed`. Generated projections
regenerated with `python3 scripts/check_planning_state.py --write`.

## Next milestone activated

None. M067 activates no successor; M068 closed independently on its own
evidence.
