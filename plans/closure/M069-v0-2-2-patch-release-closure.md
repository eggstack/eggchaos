# M069 v0.2.2 patch release closure

## Verdict

**Closed.** Eggchaos `v0.2.2` was published on 2026-12-12 from the exact
qualified candidate. All eight acceptance criteria in
[`069-v0-2-2-patch-release.md`](../069-v0-2-2-patch-release.md) are met, with
criterion 8 in its amended (pre-closure) form; the amendment and its evidence
are recorded below.

## Candidate and tag

- Qualified release candidate and tag target:
  `0a57084798fc4545b079fb84d43790efe73f89ca` (`release: prepare v0.2.2 (#106)`)
- Annotated tag: `v0.2.2`
- Tag object: `452d5901c73672afc1ab7e6183da5009907e0914`
- GitHub Release, published `2026-12-12T08:39:23Z`:
  <https://github.com/eggstack/eggchaos/releases/tag/v0.2.2>

The release-tag check confirmed that the annotated tag peeled directly to the
qualified candidate. The tag was not moved or recreated, and no locally built
binary was attached to the release.

## Hosted qualification

| Gate | Run | Result | Candidate |
| --- | --- | --- | --- |
| Preparation pull request #106 | — | 19/19 checks `SUCCESS` before the squash merge | `0a57084` |
| Ordinary hosted CI | [48948052594](https://github.com/eggstack/eggchaos/actions/runs/48948052594) | 15/15 jobs passed | `0a57084798fc4545b079fb84d43790efe73f89ca` |
| CodeQL | [48948052559](https://github.com/eggstack/eggchaos/actions/runs/48948052559) | 2/2 jobs passed | `0a57084798fc4545b079fb84d43790efe73f89ca` |
| Pre-tag release dispatch | [48948143076](https://github.com/eggstack/eggchaos/actions/runs/48948143076) | `release-contract`, `qualify`, and all five artifact jobs passed | `0a57084798fc4545b079fb84d43790efe73f89ca` |
| Tag-triggered release | [48950665740](https://github.com/eggstack/eggchaos/actions/runs/48950665740) | `release-contract`, `qualify`, and all five artifact jobs passed | `0a57084798fc4545b079fb84d43790efe73f89ca` |

The ordinary CI run covered the three `check` jobs, `performance-provenance`,
all eight `language-clients` legs, both `python-native` legs, and `api-gate`.
The tag-triggered run was started by the `v0.2.2` tag push and is the sole
source of the released assets.

The `qualify` job (workflow unchanged since `v0.2.1`) ran
`scripts/release-smoke.sh`, the datagram budget benchmark,
`EGGCHAOS_FUZZ_RUNS=10000 ./scripts/qualify_fuzz.sh`, the checksum-pinned
Toxiproxy v2.12.0 oracle fetch and mandatory differential,
`./scripts/qualify_eggfetch.sh`, and `./scripts/release-artifact-smoke.sh`.
Every step passed.

Local gates on the release-preparation candidate before the tag:
`RUST_TEST_THREADS=4 ./scripts/check.sh` exited 0;
`check_version_coherence.py --check` reported
`{"version_coherence":"pass","workspace_version":"0.2.2","workspace_crates":8}`;
`check_lock_coherence.py --check` reported `{"lock_coherence":"pass"}`;
`check_planning_state.py --check` and `check_release_state_docs.py --check`
passed. Language-client, Python-native, api-gate, and performance-provenance
coverage came from the hosted runs above.

Environment: local Ubuntu 24.04.5 LTS with the pinned Rust 1.89.0 toolchain;
hosted runners `ubuntu-latest`/`macos-latest`/`windows-latest` for CI and
`ubuntu-22.04`/`macos-15`/`windows-2022` for the five release targets.

## Content verification and the criterion-8 amendment

The plan was registered on the premise that `v0.2.2` would ship only M066–M068
plus the dependency refresh. The verified `v0.2.1..0a57084` diff shows the
release also ships the control-plane exposure/authentication and
qualification-tooling hardening merged as `97d18cf` (PR #75, 2026-11-18). That
premise error is why criterion 8 was amended before closure.

- `git diff --name-only v0.2.1 0a57084` lists 95 files. The release-preparation
  commit itself (`git diff --stat 065898c 0a57084`) touches 27 files and
  contains no Rust source: only workspace/first-party manifests, the four
  lockfiles, `docs/release-notes-v0.2.2.md`, and planning documents.
- Source changed since `v0.2.1` is confined to
  `crates/eggchaos-server/src/{admin.rs,config.rs,runtime/control.rs}`,
  `crates/eggchaos-server/src/runtime/datagram/model.rs` (comment removals
  only), `crates/eggchaos-cli/src/main.rs`,
  `crates/eggchaos-toxiproxy/src/lib.rs`, their tests and examples, and
  `api/openapi/eggchaos-v1.yaml`.
- The OpenAPI change is a single enum line: the error `code` enum gains
  `invalid_host`, `invalid_origin`, and `unsupported_media_type`. No path,
  operation, parameter, or request/response shape changed.
- `eggchaos-core`, `eggchaos-experiment`, `eggchaos-protocol`, and
  `eggchaos-embed` source is unchanged since `v0.2.1`, so RNG vectors, fault
  semantics, wire DTOs, and Scenario semantics are untouched.

## Documentation correction (post-publication)

The first published version of `docs/release-notes-v0.2.2.md` framed the
release as M066–M068 plus "the dependency and metadata refresh already
published in `v0.2.1`", claimed no Rust runtime, config-schema, or OpenAPI
change, and listed `eggfetch-core 0.4.0` as unchanged from `v0.2.1`. All three
statements were wrong:

- the dependency refresh landed on `main` after `v0.2.1`: `54efb50` moved
  `eggfetch-core` to the `0.4.0` requirement and `5df92a3` refreshed the
  lockfiles to `0.4.1`;
- the release ships the `97d18cf` control-plane and tooling hardening;
- `v0.2.1` shipped `eggfetch-core 0.3.0`.

The notes were corrected and the GitHub Release body was re-synchronized with
them. The correction changes documentation only: no tag, asset, checksum,
package version, or crates.io publication was altered.

## Eggstack dependency versions

Checked on the release candidate (`0a57084`):

| Crate | Version | Use |
| --- | --- | --- |
| `eggress-relay` | `1.0.12` (unchanged from `v0.2.1`) | Bidirectional relay primitive; Eggchaos does not use the broader Eggress proxy/runtime crates. |
| `eggfetch-core` | `0.4.1` (requirement `0.4.0`; `v0.2.1` shipped `0.3.0`) | CLI control HTTP and the Eggfetch `Dialer` integration. |
| `eggserve-server` | `0.5.0` (unchanged) | Admin HTTP/1 server. |
| `eggserve-primitives` | `0.2.3` (unchanged) | Admin HTTP primitives. |

## Crates.io publication

All eight Rust workspace crates were published with `cargo publish --locked` in
dependency order. Cargo package verification succeeded for each crate, and
each publish completed after registry visibility:

1. `eggchaos-core 0.2.2`
2. `eggchaos-experiment 0.2.2`
3. `eggchaos-eggfetch 0.2.2`
4. `eggchaos-protocol 0.2.2`
5. `eggchaos-server 0.2.2`
6. `eggchaos-toxiproxy 0.2.2`
7. `eggchaos-cli 0.2.2`
8. `eggchaos-embed 0.2.2`

## GitHub release artifacts

The release contains five binaries and their `.sha256` sidecars. Each digest
was verified with `sha256sum -c` against its sidecar in the downloaded tag-run
artifacts, and matches GitHub's own uploaded asset digest for that file. No
binary was rebuilt locally.

| Target | Binary | SHA-256 |
| --- | --- | --- |
| `x86_64-unknown-linux-gnu` | `eggchaos-v0.2.2-x86_64-unknown-linux-gnu` | `597369dd065a07c01daaaf286a389a8d6e4162c31a1dabd1b0a5ec00c2b74b18` |
| `aarch64-unknown-linux-gnu` | `eggchaos-v0.2.2-aarch64-unknown-linux-gnu` | `0a5bdc2f29962187c9594219c20ef6347f171fb48666546bb4c9781f9971644b` |
| `x86_64-apple-darwin` | `eggchaos-v0.2.2-x86_64-apple-darwin` | `a68f0a8a518e4b50aac20706b02a98b727f69b14784866f88731bd667a4052b0` |
| `aarch64-apple-darwin` | `eggchaos-v0.2.2-aarch64-apple-darwin` | `0ec12c99024c8c37453ebaa54f33adaeddb82482f35f1b837a2448f6b4b053d3` |
| `x86_64-pc-windows-msvc` | `eggchaos-v0.2.2-x86_64-pc-windows-msvc.exe` | `bc3dc13430df641dc973643874a291987a2373b7fc8ed7533ee9df347d97c048` |

GitHub's asset list confirms all ten files (five binaries, five sidecars) are
present on the published release.

## Fresh install

- A separate `CARGO_HOME` installed the published `eggchaos-cli 0.2.2` from
  crates.io with `cargo install --locked`.
- `/tmp/v022_install/bin/eggchaos --json version` returned
  `{"api":"v1","version":"0.2.2"}`.

## Acceptance criteria verdict

1. **Met.** Every first-party version and intra-workspace requirement is
   `0.2.2`; the four lockfiles agree and the version/lock coherence guards
   pass. The refreshed lockfiles moved only `eggchaos-*` versions.
2. **Met.** Current-release documentation states `v0.2.2` only after the tag
   and GitHub Release existed; before that it stated `v0.2.1` accurately.
   `check_release_state_docs.py --check` passes.
3. **Met after the documented correction.** The notes record the shipped
   changes, unchanged contracts, distribution list, and dependency versions.
4. **Met.** The full local gate exited 0 and exact-head hosted CI
   (`48948052594`, 15/15) plus CodeQL (`48948052559`, 2/2) are green on
   `0a57084`.
5. **Met.** Pre-tag dispatch `48948143076` and tag-triggered release
   `48950665740` each passed all seven jobs on the tag target.
6. **Met.** All eight crates are published at `0.2.2` in dependency order, and
   a clean-cache install reports `0.2.2`.
7. **Met.** Five binaries and five sidecars, all from the tag run, with
   sidecar-matching and GitHub-reported SHA-256 values.
8. **Met as amended.** The preparation commit changes no Rust source; the
   shipped route set, fault semantics, RNG vectors, Scenario semantics,
   Toxiproxy fault profiles, artifact targets, and budget thresholds are
   unchanged; the only contract additions are the optional
   `[admin].allowed_hosts` key and the three new error codes.

## Residual findings

- **M063/M065 registry text is stale.** Both plans shipped their implementation
  in `97d18cf` (PR #75) but remain `active` in `plans/registry.md`, whose rows
  still describe an uncommitted local candidate. This record neither closes
  them nor rewrites their rows: closure needs their own acceptance-criteria
  evaluation and records. They require a follow-up corrective or a dedicated
  closure pass.
- **`v0.2.2` is a behavior-changing patch.** The control-plane tightening is
  intentional and documented, but it is observable for admin clients that send
  a non-default `Host`, non-JSON mutation bodies, or non-loopback binds. Only
  documentation was corrected; no compatibility shim was added.
- **M068 measurement tail stands.** The unmatched-p95 ratio remains
  host-jitter sensitive (median 2.13, range 1.95–2.68 in the recorded sample,
  one crossing in 12 runs). Thresholds were not retuned.
- The datagram budget benchmark ran on hosted runners, so its absolute
  throughput values remain runner-dependent by design.

## Follow-on

M069 activates no successor. A defect in a published `0.2.2` artifact requires
a new patch release; the immutable tag and crates.io versions must not be
rewritten.
