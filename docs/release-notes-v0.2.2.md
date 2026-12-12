# Eggchaos v0.2.2 release notes

Status: **prepared** — qualified locally and awaiting the pre-tag dispatch, the
annotated tag, and publication. This line is updated to `published` only after
the tag and the crates.io publication exist.

`v0.2.2` is a patch release of the v0.2 series. It ships the three
2026-12-11 follow-up correctives that closed as M066, M067, and M068, together
with the dependency and metadata refresh already published in `v0.2.1`. It
preserves the published v0.2 native API, configuration schema, deterministic
contracts, Scenario semantics, OpenAPI surface, and Toxiproxy compatibility
profiles.

## Changes

- **Datagram association-capacity test determinism (M066).** The one
  non-deterministic `simultaneous_new_clients_respect_global_and_proxy_caps`
  assertion is corrected as a test-shape defect, not a runtime defect: the
  association registry is keyed by client `SocketAddr`, UDP has no
  `TIME_WAIT`, and a bind/send/drop loop can therefore be handed a
  just-released source port, so two logical clients can share one association.
  The capacity waves now hold every client socket open, which makes the client
  addresses distinct by construction and keeps the capacity assertions exact.
  A characterization test pins the keying rule. No capacity, idle-timeout,
  reaper, fault, or wire-format behavior changed.
- **Hosted CI scheduling and dependency-bump landability (M067).** `push` is
  scoped to `main` and a per-ref concurrency group cancels superseded runs,
  so a pull-request branch no longer produces a second full run. The
  `main-protection` ruleset's sixteen required contexts are recorded in
  `.github/required-checks.json` and verified by a stdlib guard that fails
  closed on drift. The root Cargo Dependabot group covers the
  workspace-inherited crates so the weekly fan-out is one reviewable pull
  request; a cross-workspace bump still lands as a consolidated lockfile
  change.
- **Datagram performance-budget measurement robustness (M068).** The M048 Tier B
  budget is now decided from the median of paired per-round ratios instead of a
  ratio of medians, so a round in which the whole runner is slow moves
  numerator and denominator together. An incomplete sample set is reported as
  inconclusive rather than as a pass. **No threshold changed**: the M023 and
  M024 budgets are byte-identical to `v0.2.1`.
- Aligns all eight Rust workspace crates, the standalone native crate, and the
  Python and TypeScript clients at `0.2.2`, and refreshes the four lockfiles.

No Rust runtime source, native wire operation, configuration schema, RNG
contract, Scenario semantic, OpenAPI surface, fault semantic, Toxiproxy
compatibility profile, artifact target, or datagram budget threshold changed for
this patch.

## Distribution

The Rust workspace crates are published on crates.io at `0.2.2` in this
dependency order: `eggchaos-core`, `eggchaos-experiment`,
`eggchaos-eggfetch`, `eggchaos-protocol`, `eggchaos-server`,
`eggchaos-toxiproxy`, `eggchaos-cli`, `eggchaos-embed`.

The GitHub Release includes five qualified CLI binaries and their SHA-256
sidecars for `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`,
`x86_64-apple-darwin`, `aarch64-apple-darwin`, and
`x86_64-pc-windows-msvc`. Artifacts come from the tag-triggered release
workflow; no local rebuild is attached.

Install with Rust 1.89 or newer:

```sh
cargo install eggchaos-cli --version 0.2.2 --locked
```

## Dependency graph

The used Eggstack dependency versions are unchanged from `v0.2.1`:
`eggress-relay 1.0.12`, `eggfetch-core 0.4.0`, `eggserve-server 0.5.0`,
and `eggserve-primitives 0.2.3`.
