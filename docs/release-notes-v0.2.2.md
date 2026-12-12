# Eggchaos v0.2.2 release notes

Status: **published**. `v0.2.2` is the current Eggchaos release (annotated
tag `v0.2.2` on candidate
`0a57084798fc4545b079fb84d43790efe73f89ca`, GitHub Release
[eggchaos v0.2.2](https://github.com/eggstack/eggchaos/releases/tag/v0.2.2)).

`v0.2.2` is a patch release of the v0.2 series. Its most consequential
content is the control-plane exposure/authentication hardening that merged on
`main` after `v0.2.1` (PR #75, commit `97d18cf`), together with the
associated qualification-tooling hardening. It also ships the three
2026-12-11 follow-up correctives that closed as M066, M067, and M068, plus the
dependency and metadata updates that landed on `main` after `v0.2.1`.

The hardening tightens the native admin listener and the unauthenticated
Toxiproxy compatibility listener. Operators upgrading from `v0.2.1` should
read the first change bullet and the compatibility paragraph below before
deploying.

## Changes

- **Control-plane exposure and authentication hardening.** Every native admin
  request must now carry a `Host` authority matching the bind-derived defaults
  (the bound socket authority, plus `localhost`, `127.0.0.1`, and `[::1]`
  with the bound port for loopback binds) or an entry in the new optional
  `[admin].allowed_hosts` list; a missing or unlisted `Host` returns
  `403` `invalid_host`. State-changing requests with a non-empty body must
  send `Content-Type: application/json` (`415`
  `unsupported_media_type` otherwise), and any `Origin` on a state-changing
  request must be `http`/`https` with an allowed authority (`403`
  `invalid_origin`; `Origin: null` is rejected). Non-loopback admin binds
  also require a bearer token of at least 32 non-whitespace bytes, and failed
  authentication is budgeted per peer IP (five-failure burst, one token per
  second), so exhausted peers receive `429` with `Retry-After: 1`. The
  native error `code` enum gains `invalid_host`, `invalid_origin`, and
  `unsupported_media_type`. The Toxiproxy compatibility API adds no
  authentication of its own, so it now refuses non-loopback binds; exposing it
  requires the explicit `ToxiproxyHttp::start_with_public_bind` opt-in.
- **Qualification-tooling and repository hardening.** Both Toxiproxy oracle
  fetchers stage the download in a private temporary directory and verify the
  pinned SHA-256 before use, with cleanup on exit and on signal.
  `scripts/check_repository_security_state.py` adds a read-only,
  authenticated-`gh` readback of the repository security settings that is
  deliberately not wired into pull-request CI, and a CodeQL workflow covers
  the Actions and Rust sources. `docs/control-plane.md`,
  `docs/configuration.md`, and `docs/toxiproxy.md` record the exposure
  guidance, the cleartext-transport limitation, and the idle-timeout and
  `max_connections` resource envelopes.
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
  M024 budget thresholds are unchanged from `v0.2.1`.
- Aligns all eight Rust workspace crates, the standalone native crate, and the
  Python and TypeScript clients at `0.2.2`, and refreshes the four lockfiles.

The native route set and request/response shapes, RNG v1 vectors, Scenario
V1/V2 semantics, Toxiproxy compatibility fault profiles, artifact targets, and
datagram budget thresholds are unchanged by this patch. The configuration
schema stays at version 1 and the only added key is the optional
`[admin].allowed_hosts`; an existing `v0.2.1` configuration remains valid
unless it binds the admin listener to a non-loopback address with a token
shorter than 32 non-whitespace bytes, which now fails validation. The
observable compatibility changes are the intentional control-plane tightening
above: clients must send an allowed `Host`, non-empty mutation bodies must be
JSON, a state-changing request must not carry a disallowed `Origin`, and a
non-loopback Toxiproxy compatibility bind needs an explicit opt-in.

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

`eggress-relay 1.0.12`, `eggserve-server 0.5.0`, and
`eggserve-primitives 0.2.3` are unchanged from `v0.2.1`. `eggfetch-core`
moved from `0.3.0` in `v0.2.1` to `0.4.1` here (direct requirement
`0.4.0`, resolved `0.4.1` in the root and `benchmarks/` lockfiles).
