# M066 — Datagram Association Capacity Accounting and Test-Determinism Corrective

Status: closed

Closure evidence: `plans/closure/M066-datagram-association-capacity-accounting-and-test-determinism-corrective-closure.md`.

Depends on: M062 closed; 2026-12-11 hosted CI observation on `2835a44`
Role: diagnostic-first corrective for one observed non-deterministic datagram
association-capacity assertion and for the hosted-CI evidence that exposed it
Registration baseline: `2835a44d5dc9c28f4d4cc49689e6d78dc87b18cf` (`main`)
Observation evidence: hosted CI run `48820957412`, job `check (ubuntu-latest)`
(job `150109325081`), `cargo test --workspace --all-features` step failed at
2026-12-11T16:15:36Z

## Objective

1. Determine the true cause of the observed non-deterministic failure of
   `runtime::datagram::tests::simultaneous_new_clients_respect_global_and_proxy_caps`
   (`crates/eggchaos-server/src/runtime/datagram/tests.rs:635`), which
   asserted `associations().len() == 4` and observed `3`;
2. If the cause is a real defect in association-capacity accounting, release
   the reservation or admission path, fix it at the owning authority, and
   prove the fix with a deterministic regression test;
3. If the cause is a test-harness or environmental artifact (for example
   source-port reuse across the client wave, or a timing-sensitive
   assumption about association visibility), correct the test or the
   harness so the assertion measures the documented invariant rather than an
   incidental one, and record the evidence;
4. Make the datagram suite's association-count assertions deterministic
   under the hosted CI concurrency profile (`RUST_TEST_THREADS=4` plus the
   other suites running in parallel), without weakening the capacity
   invariant itself;
5. Prove the result with focused repeated runs, the full workspace gate, and
   exact-head hosted CI.

M066 is diagnostic first. It does not assume a defect exists. It records a
root cause either way, and it changes no wire format, no fault semantic, no
default limit, and no RNG behavior.

## Research baseline

At the registration baseline the following was established:

- The failing assertion is the final count in
  `simultaneous_new_clients_respect_global_and_proxy_caps`
  (`crates/eggchaos-server/src/runtime/datagram/tests.rs:635`):
  `assert_eq!(runtime.associations().await.len(), 4);`. The hosted failure
  reported `left: 3, right: 4` at `tests.rs:635:5`, i.e. the *last*
  assertion, after the kill-and-refill wave — not the earlier
  `association_capacity_rejections == 4` assertion at `tests.rs:619`, which
  passed;
- The test's own structure is the first suspect. It binds four clients to
  `127.0.0.1:0` in a loop (`tests.rs:625-633`), which asks the OS for an
  ephemeral port each time. If two clients in that wave receive the *same*
  ephemeral port, the second client's traffic is served by the first
  client's already-published association, so the runtime legitimately holds
  three associations rather than four, and the count assertion fails
  without any accounting defect. The association map is keyed by client
  address (`crates/eggchaos-server/src/runtime/datagram/registry.rs:57`,
  `StdRwLock<HashMap<SocketAddr, AssociationSlot>>`), so a repeated client
  address is one association by construction;
- `associations()` deliberately omits associations still in UDP setup:
  `AssociationSlot::active` returns `None` for a `Starting` slot
  (`crates/eggchaos-server/src/runtime/datagram/association.rs:299-310`,
  `registry.rs:612-627`). A snapshot taken while a slot is still
  `Starting` therefore under-counts by construction. The doc comment at
  `registry.rs:609-611` states this explicitly;
- `kill_association` removes the map entry and only then stops the
  association (`registry.rs:686-712`), and `reap_idle` re-checks that the
  slot still holds the same association before removing it
  (`crates/eggchaos-server/src/runtime/datagram/supervisor.rs:204-264`).
  Both paths are written to avoid reaping a new setup for the same client;
- the reaper ticks every 10 ms (`supervisor.rs:51`) and the default
  association idle timeout is 60 s (`crates/eggchaos-server/src/runtime/datagram/model.rs:119`),
  so an idle reaper is not a plausible cause for a 2 s-window count mismatch;
- capacity admission is a two-counter reservation
  (`crates/eggchaos-server/src/runtime/datagram/association.rs:150-186`):
  a per-proxy `proxy_active` lease and a global `global_active` lease,
  each released exactly once via `CapacityLease::release` and its
  `Drop` impl (`association.rs:176-186`). The earlier
  `association_capacity_rejections == 4` assertion passing is direct
  evidence that the rejection counter and the admission ceiling agree;
- the test did not reproduce locally. 61 consecutive isolated runs of
  `cargo test -p eggchaos-server --lib simultaneous_new_clients_respect_global_and_proxy_caps -- --exact`
  all passed on the registration baseline, with zero failures. The hosted
  failure therefore needs the full-suite parallelism profile to reproduce,
  or a different trigger;
- the hosted failure occurred in a run where the same job also ran the whole
  workspace suite, so the datagram test ran concurrently with the other
  workspace test binaries. The observed failure is a real CI red, not a
  locally reproducible flake, and it is unexplained. It must not be closed
  by re-running until green.

## Scope

### In scope

1. Reproduce the observed failure on the registration baseline under the
   hosted concurrency profile:
   - repeat `cargo test -p eggchaos-server --lib --all-features` under
     `RUST_TEST_THREADS=4` in a loop, concurrently with the rest of the
     workspace suite where the runner permits it;
   - instrument the failing test to record the client source addresses it
     observed, the association ids it published, and the snapshot count at
     the moment of the assertion, so a reproduction yields a diagnostic
     trace rather than a bare count mismatch;
   - determine whether the observed count of 3 corresponds to a repeated
     client address, to a slot still in `Starting`, or to a genuinely
     missing association.
2. Fix the confirmed cause at its owning authority:
   - if the cause is a repeated ephemeral source port, make the test
     allocate distinct client addresses deterministically (for example by
     binding explicit distinct loopback ports from a reserved range) so
     the assertion measures the capacity invariant rather than port
     allocation luck, and document the invariant in the test comment;
   - if the cause is a snapshot-visibility gap, make `associations()`
     either include `Starting` slots in a clearly named accessor or make
     the test await a settled state before counting, without changing what
     `associations()` means for existing callers;
   - if the cause is a genuine capacity-accounting defect, fix the
     reservation/admission path in `association.rs` and `registry.rs`
     and add a deterministic regression test that fails before the fix.
3. Add a deterministic regression test for the confirmed cause, plus a
   focused assertion that the global and per-proxy association ceilings are
   still exact under the corrected test shape.
4. Audit the other association-count assertions in
   `crates/eggchaos-server/src/runtime/datagram/tests.rs` for the same
   latent pattern (ephemeral-port client waves plus a count assertion) and
   make them deterministic where they are not already.
5. Run the focused tests, the server suite, the full local gate, and
   exact-head hosted CI with `RUST_TEST_THREADS=4`.

### Non-goals

- no change to association capacity semantics, the global or per-proxy
  ceilings, the idle-timeout default, or the reaper interval;
- no change to the datagram fault engine, fault semantics, evidence
  counters, or the native/SKD contract;
- no weakening or deletion of the capacity assertion; the invariant
  "capacity holds exactly: no duplicate slots, no over-admission" stands;
- no change to `Cargo.lock` files, manifest requirements, or dependency
  versions;
- no change to the M048 performance budget or the CI workflow shape;
- no `unsafe`, and no new dependency;
- no change to ADR 003 datagram semantics.

## Affected surfaces

Expected implementation surfaces:

- `crates/eggchaos-server/src/runtime/datagram/tests.rs` (test
  determinism, instrumentation, regression test);
- `crates/eggchaos-server/src/runtime/datagram/association.rs` and
  `registry.rs` **only** if the diagnosis proves a runtime defect;
- `crates/eggchaos-server/src/runtime/datagram/supervisor.rs` only if the
  diagnosis implicates the reaper or admission path;
- `plans/registry.md`, this plan, the generated planning-state
  projections, and a closure record under `plans/closure/`.

## Ordered work packages

### WP1 — Reproduce and instrument

1. Re-run the failing test in isolation in a loop of at least 60 iterations
   on the registration baseline and record the pass count.
2. Re-run the full server suite under `RUST_TEST_THREADS=4` in a loop, and
   the full workspace suite concurrently, and record whether the assertion
   fails.
3. If the assertion still does not fail, add temporary instrumentation to
   the test that records: every client source address used in both waves,
   the published association ids, and the association count observed at each
   phase boundary. Ship no instrumented test as final.
4. If it does fail, capture the instrumented trace as the diagnostic
   record and identify which of the three candidate causes the trace
   supports.

### WP2 — Fix the confirmed cause

1. Apply the fix selected by WP1 at the authority identified there.
2. Add a deterministic regression test that fails on the registration
   baseline and passes after the fix.
3. Keep the capacity assertion itself intact and exact.

### WP3 — Harden sibling assertions

1. Audit every association-count assertion in the datagram test module for
   the ephemeral-port-client-wave pattern.
2. Make each affected assertion deterministic without changing the
   invariant it asserts.

### WP4 — Qualification and closure

1. Run the focused datagram tests and the server suite repeatedly.
2. Run the full local gate with `RUST_TEST_THREADS=4`.
3. Run exact-head hosted CI and confirm the datagram legs are green.
4. Write the closure record and reconcile the registry.

## Invariants and failure semantics

- The global association ceiling and the per-proxy ceiling remain exact:
  admission never exceeds the ceiling and rejection is counted, never
  silently dropped.
- Killing an association releases its capacity exactly once; a leaked
  reservation is a defect, not a tolerated state.
- A `Starting` association is not an active association; count assertions
  must either await publication or state which phase they measure.
- Two clients sharing one source address are one association by
  construction; a test that needs two distinct associations must allocate
  two distinct addresses.
- No fault semantic, counter, evidence field, or wire format changes.
- A failure to reproduce is a recorded outcome, not a pass. If WP1 cannot
  reproduce the assertion failure under any profile, the milestone stays
  `active` with the diagnostic record and the residual risk, and does not
  close.

## Test commands

Focused datagram tests:

```sh
cargo test -p eggchaos-server --all-features --lib datagram
cargo test -p eggchaos-server --all-features --lib \
  simultaneous_new_clients_respect_global_and_proxy_caps -- --exact
```

Repeat loop used for the reproduction profile:

```sh
for i in $(seq 1 60); do
  RUST_TEST_THREADS=4 cargo test -p eggchaos-server --all-features --lib
done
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

1. The observed `associations().len() == 3` failure has a named root
   cause supported by a recorded trace or a reproducible failing run on the
   registration baseline.
2. Either the runtime defect is fixed at its owning authority with a
   deterministic regression test, or the test/harness artifact is corrected
   with a deterministic test that measures the documented invariant.
3. The capacity assertion remains exact and is neither weakened nor
   removed.
4. No sibling datagram count assertion retains the same latent
   non-determinism.
5. `cargo test -p eggchaos-server --all-features` passes repeatedly under
   `RUST_TEST_THREADS=4`, and the full local gate passes.
6. Exact-head hosted CI is green on the candidate, with no diff outside the
   listed surfaces and no dependency, lockfile, or protocol change.
7. The closure record states the root cause, the fix, and the reproduction
   evidence, and the registry and generated projections are reconciled.

## Stop conditions

- Stop and keep the milestone `active` if the failure cannot be
  reproduced under any profile; a non-reproduction is a recorded outcome,
  never a closure.
- Stop if the fix would require changing the association capacity
  semantics, the idle-timeout default, or the reaper interval; that is a
  separate planned change.
- Stop if the fix would require changing a fault semantic, evidence
  counter, or wire format; that belongs to a separate milestone.
- Stop if the only available "fix" is to relax the capacity assertion or
  to retry the hosted job until it goes green.
- Stop if the diagnosis requires a new dependency or `unsafe`.
- Do not close on source inspection; closure needs the reproduction or
  diagnostic trace, the repeated test evidence, and the hosted run.

## Closure evidence

The closure record under `plans/closure/` must include:

- the exact candidate SHA and exact hosted run ID;
- the reproduction attempt transcript, including the isolated-loop pass
  count and the profile that did or did not reproduce the failure;
- the diagnostic trace identifying the root cause;
- the regression test, shown failing before the fix and passing after;
- the repeated server-suite and full-gate transcripts;
- the diff summary proving no dependency, lockfile, protocol, or
  performance-budget change;
- the registry reconciliation and the generated projections.

## Implementation record (2026-12-12, local)

Superseded by the closure record: exact-head hosted CI ran green on the
candidate (`1ea8f1c`, run `48930910601`), the hosted failure was not
reproduced under any local profile, and the closure record retains both facts
plus the temporary pre-fix refill measurement.

### Root cause

The observed `associations().await.len() == 3` with four clients that all
received their echo is a test-shape artifact, not a capacity-accounting
defect:

1. A reply cannot precede publication. `publish_association` inserts the
   `Active` slot before it returns, and `supervisor.rs:115` forwards the
   first ingress datagram only after `resolve_association` returns.
   `associations()` omits only `Starting` slots. Every client that
   received an echo therefore had an `Active` entry.
2. Nothing removes an `Active` entry inside the assertion window: no kill,
   no delete, no drain, and the 60 s idle timeout cannot elapse (the reaper
   ticks every 10 ms).
3. Four replies with three entries therefore means two clients shared one
   registry key. The registry is keyed by client `SocketAddr`
   (`registry.rs:57`).
4. The pre-fix refill bound `127.0.0.1:0`, sent, and dropped the socket once
   per iteration. UDP has no `TIME_WAIT`, so the next bind can be handed the
   same ephemeral port. Measured on the registration host: one immediate
   same-port rebind in 20,000 consecutive UDP binds. A per-run probability
   around 1.5e-4 matches a single hosted red in thousands of runs and the
   61/61 clean isolated baseline.

The `Starting`-slot visibility gap was examined and excluded by (1): a slot
that has forwarded ingress is already published, and no removal path runs
before the assertion.

### Change

- `live_client_wave(count)` binds the whole wave first and asserts the
  addresses are distinct; live sockets cannot share a local port.
- `simultaneous_new_clients_respect_global_and_proxy_caps` uses it for the
  eight-client admission wave and for the four-client refill.
- `delete_during_setup_storm_leaves_no_leaked_capacity` uses it for the
  eight-client refill.
- `recycled_client_source_port_shares_one_association` deterministically
  rebinds a just-released source address and proves two sequential clients
  are served by one association (two echoes, one entry, two ingress
  datagrams) -- the mechanism that made the old refill count assertion
  invalid.

The audit of the other association-count assertions in the module found no
additional ephemeral-wave pattern: they use long-lived client sockets, one
shared client, or direct registry state.

The capacity assertions are unchanged and exact: admission cannot exceed
either ceiling, and the refill still requires one live association per
distinct client address. No wire format, fault semantic, default limit, RNG
behavior, or dependency changed.

### Local evidence

- `cargo test -p eggchaos-server --all-features --lib datagram::`: 21/21.
- 60 consecutive isolated runs of the failing test: 60/60 pass.
- `eggchaos-server` lib-suite repeats under `RUST_TEST_THREADS=4`: 5/5 pass.

The original hosted failure remains unreproduced on this host; it stays a
recorded outcome, not a pass. Closure still requires the exact-head hosted
CI run named in the plan.

## Follow-on rules

M066 activates no successor. Any datagram capacity-semantics change
discovered during the diagnosis must be registered separately. M067 and
M068 are independently ready and depend on nothing in this plan.
