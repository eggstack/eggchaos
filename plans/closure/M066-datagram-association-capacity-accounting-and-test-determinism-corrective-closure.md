# M066 — datagram association capacity accounting and test-determinism corrective closure

## Verdict

**Closed.** Every acceptance criterion in
[`066-datagram-association-capacity-accounting-and-test-determinism-corrective.md`](../066-datagram-association-capacity-accounting-and-test-determinism-corrective.md)
is met on the exact candidate below, and the one criterion whose
pre-fix/post-fix shape is not applicable to a test-shape defect is restated
explicitly in "Regression test" with the evidence that does exist.

## Candidate and hosted evidence

- Candidate commit (implementation head):
  `1ea8f1c6b8bb0841fdf1ecc301c21b9149b04501`
- Pull request: [#102](https://github.com/eggstack/eggchaos/pull/102)
- Hosted CI: [run 48930910601](https://github.com/eggstack/eggchaos/actions/runs/48930910601),
  conclusion `success`, `headSha` equal to the candidate above.
- Dependency review: [run 48930910583](https://github.com/eggstack/eggchaos/actions/runs/48930910583), success.
- Required-context verdict: all sixteen `main-protection` contexts reported
  on that `headSha` and reported `SUCCESS`; the check rollup contained no
  failing, cancelled, skipped, or missing required context.

Implementation commits: `80c304c` (plan registration and projections) and
`1ea8f1c` (implementation and evidence).
- Closure commit (this status transition): `8447c8ff3912a2f5cdb425e0a6aac4b0003350d3`;
  hosted CI for that commit:
  [run 48938666571](https://github.com/eggstack/eggchaos/actions/runs/48938666571),
  conclusion `success`, all sixteen required contexts reported and
  `SUCCESS`.

## Diagnostic trace

1. A reply cannot precede publication. `publish_association` inserts the
   `Active` slot before it returns, and `supervisor.rs:115` forwards the
   first ingress datagram only after `resolve_association` returns.
   `associations()` omits only `Starting` slots, so every client that
   received an echo had an `Active` entry.
2. Nothing removes an `Active` entry inside the assertion window of the
   failing test: no kill, no delete, no drain, and the 60 s idle timeout
   cannot elapse while the reaper ticks every 10 ms.
3. Four replies with three entries therefore means two clients shared one
   registry key. The registry is keyed by client `SocketAddr`
   (`crates/eggchaos-server/src/runtime/datagram/registry.rs:57`).
4. The pre-fix refill bound `127.0.0.1:0`, sent, and dropped the socket
   once per iteration. UDP has no `TIME_WAIT`, so the next bind can be handed
   the same ephemeral port. Measured on the registration host: one immediate
   same-port rebind in 20,000 consecutive UDP binds (about `1.5e-4` per run),
   which matches a single hosted red in thousands of runs and the 61/61 clean
   baseline.

The `Starting`-slot visibility gap was examined and excluded by (1).

## Reproduction attempts

The original hosted failure was **not** reproduced under any local profile.
This is recorded as an outcome, not as a pass:

| Attempt | Result |
| --- | --- |
| Isolated repeats of the failing test (baseline) | 61/61 pass |
| Isolated repeats of the failing test (post-change, 60 logged runs) | 60/60 pass |
| `cargo test -p eggchaos-server --all-features --lib datagram::` | 21/21 pass |
| `eggchaos-server` lib suite under `RUST_TEST_THREADS=4`, repeated | 5/5 pass (160 tests each) |
| Full local gate `RUST_TEST_THREADS=4 ./scripts/check.sh` | exit 0 |

## Regression test

`live_client_wave` binds the whole wave before any send and asserts the
source addresses are distinct, so live sockets cannot share a local port and
every count assertion is exact by construction. It is used by both capacity
waves of `simultaneous_new_clients_respect_global_and_proxy_caps` and by the
refill of `delete_during_setup_storm_leaves_no_leaked_capacity`.
`recycled_client_source_port_shares_one_association` characterizes the keying
rule deterministically: two sequential clients on one source address produce two
echoes, one association, `ingress_datagrams == 2`, and
`egress_datagrams == 4` (writes in both directions).

**Scope of the "failing before the fix" criterion.** This milestone fixes a
test-shape defect, not a runtime defect, so the committed regression test does
not flip from failing to passing: it pins registry behavior that was always
correct. The before/after evidence is instead:

- *Before*: a temporary reconstruction of the pre-fix refill shape (bind
  `127.0.0.1:0`, send, receive, drop, four clients per refill) under-counted
  **2 of 5000** four-client refills (about `4e-4`, consistent with the
  measured rebind rate). That is the exact mechanism that produced
  `left: 3, right: 4` in hosted run `48820957412` job `150109325081`.
  The temporary test was removed and the committed file restored
  (`git status --short` clean for `tests.rs`).
- *After*: the wave shape cannot under-count, because distinct live sockets
  cannot hold one local port; and the characterization test proves the
  address-collapse premise of the old assertion is false.

Sibling audit: the other association-count assertions in the module use
long-lived client sockets, one shared client, or direct registry state, so no
other ephemeral-wave pattern remained.

## Diff summary

- Rust: `crates/eggchaos-server/src/runtime/datagram/tests.rs` only.
- No Cargo manifest, lockfile, protocol DTO, fault semantic, capacity limit,
  idle timeout, reaper, wire format, RNG behavior, or dependency change.
- Capacity assertions remain exact and unchanged: admission can still not
  exceed either ceiling, and the refill still requires one live association per
  distinct client address.

## Unresolved findings and limitations

- The original hosted failure was never reproduced locally; its absence under
  every profile is recorded rather than claimed as a fix demonstration.
- The pre-fix mechanism is probabilistic (`1.5e-4` per run), so no local run
  can prove a negative; the deterministic characterization test is the durable
  evidence.
- `recycled_client_source_port_shares_one_association` skips its assertion on
  a host that refuses an immediate rebind (some platforms delay reuse). The
  address-collapse semantics stay covered by the racing-setup tests on such a
  host, and the skip is printed, never silently treated as a pass.

## Acceptance criteria

| Criterion | Verdict |
| --- | --- |
| Root cause identified before any change | met (publication-order trace plus measured rebind rate) |
| Capacity assertions unchanged and still exact | met |
| Deterministic regression coverage of the mechanism | met (`recycled_client_source_port_shares_one_association`) |
| No capacity, idle-timeout, reaper, fault, wire-format, or dependency change | met |
| Repeated suite and full-gate transcripts | met (5/5 suite repeats, gate exit 0) |
| Exact-head hosted CI green | met (run `48930910601` on `1ea8f1c`) |

## Registry transition

`plans/registry.md`: M066 `active` → `closed`. Generated projections
regenerated with `python3 scripts/check_planning_state.py --write`.

## Next milestone activated

None. M066 activates no successor, and no datagram capacity-semantics change is
implied.
