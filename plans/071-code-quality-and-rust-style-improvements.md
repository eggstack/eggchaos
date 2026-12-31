# M071 — Code Quality and Rust Style Improvements

Status: active

Depends on: M069 closed; 2026-12-24 code-quality audit; M070 comment house style
Role: behavior-preserving readability/maintainability refactors across the workspace; performance and resource behavior stay primary
Registration baseline: `a58166f2dd5a92f5c9692f5ccae93809b0173442` (`main`)

## Objective

Implement the safe, high-value findings from the repository-wide code-quality audit: remove confirmed dead code and redundant validation, deduplicate repeated conversions/helpers, split oversized adapter/boundary modules, and improve naming/structure while preserving all public behavior, wire shapes, error messages, determinism, and performance.

M071 does not rewrite RNG-order-sensitive hot-path loops or change public error enums; those risks are recorded as non-goals so a readability pass cannot trade away correctness or throughput.

## Research baseline

Three read-only audits covered core/experiment, server/protocol, and adapters/tooling. Confirmed findings selected for this plan:

- `eggchaos-core/src/datagram.rs::fault_delay` has an unreachable `Bandwidth` arm (its caller handles bandwidth first) and an unnecessary cast-level allow; `FaultPlan::new` duplicates `validate()`; several plan/datagram validation rechecks cannot fail because newtypes validate at construction.
- `eggchaos-experiment/src/source.rs`/`compiler.rs` duplicate phase validation and deep-clone phases only to count events.
- `eggchaos-server/src/runtime/control.rs` (1,782 lines) carries a 278-line Prometheus renderer that belongs beside `runtime/metrics.rs`; `admin.rs`/`scenario.rs` retain private dead helpers; repeated `ControlError`/`PublishError` mappings can be centralized without changing messages; `datagram/registry.rs::proxy_view` is an unused `async fn`; the stream proxy bound `1024` is repeated as a literal.
- `eggchaos-toxiproxy/src/lib.rs` (2,051 lines) mixes errors, DTOs, translation, adapter, HTTP, and 639 lines of inline tests; `CompatProfile` is needlessly non-`Copy`; `add_toxic` duplicates toxic-to-fault construction.
- `eggchaos-cli/src/main.rs::dispatch` is a 410-line match with repeated request plumbing; `eggchaos-embed` wraps an `AtomicBool` in an unnecessary `Arc` and duplicates run-lookup conversion.

No correctness-blocking defect was found; every selected item is a structural/readability change or a confirmed dead-code removal.

## Scope

### In scope

1. Core/experiment hygiene: remove the dead `fault_delay` `Bandwidth` arm and its allow; make `FaultPlan::new` delegate to `validate()`; remove provably unreachable duplicate checks where they add no invariant; replace `flattened_phases` deep clone with borrowed phase counting; deduplicate source/compiler phase validation; add `Direction::opposite` and use it in experiment direction handling.
2. Server hygiene: move Prometheus rendering from `runtime/control.rs` into `runtime/metrics.rs` (byte-identical output); delete private dead helpers `_config_error_kind` and `_fault_id`; centralize repeated error conversion/publish mapping helpers while preserving exact strings/statuses; add `MAX_STREAM_PROXIES` and replace repeated `1024`; make `proxy_view` synchronous.
3. Adapter structure: split `eggchaos-toxiproxy/src/lib.rs` into cohesive modules while preserving every public path; keep `CompatProfile` `Clone` (the activation API gate rejects `copy_impl_added`); route `add_toxic` through shared fault construction; extract CLI dispatch per-resource handlers and a small admin request context; replace embed `Arc<AtomicBool>` with `AtomicBool` and add `From<ScenarioRunLookup> for ScenarioRunView`.
4. Verification: full local gate, focused crate tests, and a datagram budget/benchmark check to confirm no performance regression.

### Non-goals

- no behavioral, wire-format, error-string, ordering, determinism, or performance change;
- no hot-path loop extraction in `engine.rs`/`stream.rs`/`datagram.rs` where RNG-draw or evidence-counter order could shift (deferred; characterization goldens would be required);
- no public API removals or breaking error-type migrations (e.g., new public error enums, removing re-exports, converting pass-through wrappers) in this pass;
- no test-monolith splitting or fixture consolidation in this pass (large churn, test-only);
- no dependency, lockfile, workflow-permission, or threshold changes.

## Affected surfaces

- `crates/eggchaos-core/src/{datagram.rs,plan.rs,lib.rs}`, `crates/eggchaos-experiment/src/{source.rs,compiler.rs,driver.rs,stream_target.rs}`;
- `crates/eggchaos-server/src/runtime/{control.rs,metrics.rs,mod.rs,datagram/registry.rs}`, `admin.rs`, `scenario.rs`, `operations.rs` as needed;
- `crates/eggchaos-toxiproxy/src/**` (new submodules + `lib.rs` re-exports);
- `crates/eggchaos-cli/src/main.rs`, `crates/eggchaos-embed/src/lib.rs`;
- `plans/registry.md`, this plan, generated planning-state blocks, and a closure record under `plans/closure/`.

## Ordered work packages

### WP1 — Core and experiment hygiene

1. Remove unreachable `Bandwidth` arm/allow and redundant validation rechecks; delegate `FaultPlan::new` to `validate()`.
2. Remove the `flattened_phases` clone and deduplicate phase validation using borrowed iteration.
3. Add `Direction::opposite` and replace hand-rolled opposite-direction matches in experiment.

### WP2 — Server hygiene

1. Move `metrics_text` rendering into `runtime/metrics.rs`, preserving exact Prometheus text.
2. Delete dead private helpers and centralize repeated error/publish mappings; preserve exact statuses and messages.
3. Add `MAX_STREAM_PROXIES` and replace literal `1024` uses; make `proxy_view` synchronous and drop its `unused_async` allow.

### WP3 — Adapter structure

1. Split toxiproxy `lib.rs` into modules with unchanged public re-exports; keep `CompatProfile` `Clone` so the activation API baseline stays drift-free; deduplicate `add_toxic` construction.
2. Extract CLI per-resource dispatch functions and an admin request helper without changing commands, JSON, or exit codes.
3. Simplify embed lifecycle/state types and run-view conversion.

### WP4 — Verification

1. Run focused crate tests plus doc/clippy/fmt and the full `./scripts/check.sh` gate.
2. Run `./scripts/benchmark_datagram.sh` (or record an inconclusive host result without changing thresholds).
3. Confirm comment guard passes, diff stat matches the planned surfaces, and write closure evidence.

## Invariants and failure semantics

- Every existing test, golden trace, property test, and route-inventory assertion passes unchanged; no test expectation is weakened.
- Prometheus output, JSON/error strings, HTTP statuses, and metric cardinality are byte-identical.
- Determinism and RNG draw order are untouched; no hot-path loop is reordered.
- No new `#[allow(...)]` is introduced; removed dead-code allows correspond to deleted code.
- Public API paths remain available (new modules re-export); additive helpers only.
- No lockfile/dependency/workflow threshold changes.

## Test commands

```sh
cargo test -p eggchaos-core --all-features
cargo test -p eggchaos-experiment --all-features
cargo test -p eggchaos-protocol --all-features
cargo test -p eggchaos-server --all-features
cargo test -p eggchaos-cli --all-features
cargo test -p eggchaos-toxiproxy --all-features
cargo test -p eggchaos-embed --all-features
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo doc --workspace --all-features --no-deps
./scripts/benchmark_datagram.sh
./scripts/check.sh
```

## Acceptance criteria

1. All WP1–WP3 refactors are implemented; no selected dead code or duplicated validation/conversion remains.
2. Existing tests pass unchanged; clippy with `-D warnings`, fmt, doc, and the full local gate are green.
3. Public API paths, wire/JSON/HTTP/Prometheus outputs, error strings, determinism, and performance behavior are preserved.
4. No new lint suppressions; removed allows were tied to deleted dead code.
5. Datagram benchmark/budget verification passes, or a host-inconclusive result is recorded without threshold changes.
6. Diff stays within the listed surfaces and includes no dependency, lockfile, or workflow-threshold changes.

## Stop conditions

- Stop if a refactor requires changing observable JSON, HTTP status, error text, Prometheus bytes, or test expectations.
- Stop if a hot-path change could alter RNG draw order, evidence counter ordering, or measured throughput without characterization evidence.
- Stop if a public API removal would be required; defer or make it additive instead.
- Stop if the full local gate reveals any regression; fix or revert the offending refactor before closing.

## Closure evidence

The closure record must include:

- exact candidate commit and full local gate transcript (guards, fmt, clippy, tests, doc);
- focused test results and datagram benchmark/budget outcome;
- before/after diff summary and confirmation of no threshold/lockfile/API break;
- list of deleted dead code/duplication and module moves;
- comment-style guard result and planning-state check output.

## Follow-on rules

Deferred high-risk items (god-file decomposition beyond the metrics move, hot-path loop extraction, test-monolith splitting, public error-type migration, and compatibility re-export deprecation) require separate plans with characterization evidence. Future refactors keep standard Rust style and must not regress performance or bounded-resource behavior.
