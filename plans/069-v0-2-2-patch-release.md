# M069 — v0.2.2 Patch Release

Status: closed
Depends on: M066, M067, M068 closed; M062 (v0.2.1 publication authority)
Role: patch release carrying the control-plane/qualification-tooling hardening
merged after `v0.2.1` and the three 2026-12-11 follow-up correctives; no native
route, fault-semantic, RNG, Scenario, or budget change

## Objective

Prepare, qualify, and publish Eggchaos `v0.2.2` from one exact `main`
candidate that contains the closed M066, M067, and M068 work. Align every
first-party package version to `0.2.2`, refresh the four lockfiles, update
current-release documentation, then qualify through a pre-tag dispatch, cut an
annotated `v0.2.2` tag, publish the eight Rust workspace crates, and attach
the five qualified CLI binaries with SHA-256 sidecars to the GitHub Release.

`0.2.2` is a patch in the v0.2 series. Because it is cut from `main`, it
carries everything merged since `v0.2.1`: the control-plane
exposure/authentication and qualification-tooling hardening (`97d18cf`, PR
#75), the M066–M068 correctives, and the dependency/metadata refresh. It
changes no native route, fault semantic, RNG vector, Scenario semantic,
Toxiproxy fault profile, artifact target, or datagram budget threshold; the
hardening adds the optional `[admin].allowed_hosts` key, the `invalid_host`,
`invalid_origin`, and `unsupported_media_type` error codes, and tighter admin
and compatibility-listener rules.

## Baseline and dependencies

- Baseline: `065898c` (PR #102, the M066–M068 merge on `main`).
- Immutable published baseline: M058's `v0.2.0` and M062's `v0.2.1`.
- Release hardening and workflow authorities: M059 (security/dependency
  hardening) and M056/M057 (release-contract DAG and its hosted qualification).
- Credentials and irreversible actions remain owner-controlled: crates.io
  publication and GitHub Release creation are explicit owner actions taken from
  the tagged candidate. The release workflow itself holds `contents: read` and
  publishes no package.

## Scope

In scope:

- `0.2.1` → `0.2.2` for the workspace package version, every
  intra-workspace path requirement, the standalone `eggchaos-native` crate, the
  Python and TypeScript clients, and the internal benchmarks package;
- refresh of the root, `benchmarks/`, `fuzz/`, and `bindings/python-native/`
  lockfiles;
- `docs/release-notes-v0.2.2.md`, `SECURITY.md`, `README.md`, and the
  current-release statements in the architecture documents;
- the already-merged control-plane/qualification-tooling hardening
  (`97d18cf`) and the M066–M068 correctives carried by the candidate; M069
  does not modify them;
- pre-tag dispatch qualification, the annotated tag, crates.io publication in
  dependency order, and the GitHub Release artifacts.

Non-goals:

- no new Rust runtime/API change, native route, configuration schema change,
  RNG vector, Scenario semantic, OpenAPI contract, fault semantic, Toxiproxy
  compatibility profile, artifact target, or datagram budget threshold
  introduced by M069 itself (the candidate's control-plane additions ship as
  merged);
- no language-registry publication; it stays deferred per package under M058;
- no change to M063, M064, or M065 scope;
- no rewrite of any historical plan, closure record, or retained qualification
  artifact.

## Affected crates

All eight published Rust workspace crates (`eggchaos-core`,
`eggchaos-experiment`, `eggchaos-eggfetch`, `eggchaos-protocol`,
`eggchaos-server`, `eggchaos-toxiproxy`, `eggchaos-cli`,
`eggchaos-embed`), the standalone `eggchaos-native` crate, and the
`bindings/python-client` and `bindings/typescript-client` packages.

## Work packages

1. **WP1 version alignment.** Bump every first-party version and
   intra-workspace requirement to `0.2.2`; refresh the four lockfiles; prove
   coherence with `scripts/check_version_coherence.py` and
   `scripts/check_lock_coherence.py`.
2. **WP2 documentation.** Add `docs/release-notes-v0.2.2.md`; update
   current-release statements at publication time only, leaving `v0.2.1`
   accurately described as the published release until the tag exists.
3. **WP3 local and hosted qualification.** Full local gate plus exact-head
   hosted CI on the preparation candidate.
4. **WP4 pre-tag dispatch.** `gh workflow run release.yml` on `main`; all
   seven jobs (`release-contract`, `qualify`, five artifact legs) green.
5. **WP5 tag and tag-triggered release.** Annotated `v0.2.2` on the exact
   qualified `main` candidate; tag run green; artifacts downloaded from it.
6. **WP6 crates.io publication.** `cargo publish --locked` for each crate in
   dependency order: `core`, `experiment` and `eggfetch`, `protocol`,
   `server`, `toxiproxy` and `cli`, `embed`.
7. **WP7 GitHub Release.** Five binaries and five SHA-256 sidecars from the tag
   run, with the published release notes.
8. **WP8 closure.** Publish-state documentation updates, closure record,
   registry reconciliation, and regenerated projections.

## Invariants and failure semantics

- The release-contract gate owns tag/version agreement: a tag run fails before
  any expensive job when `tag` (minus `v`) does not equal the workspace
  version.
- Publish order is a hard dependency order; a crate whose published dependency
  is missing cannot be published.
- No local rebuild may be attached to the GitHub Release; artifacts come from the
  tag-triggered workflow only.
- Version coherence must hold across all four lockfiles; a root-only bump fails
  the M059 guard.
- A cancelled or skipped required context is never a pass.

## Test commands

```sh
python3 scripts/check_version_coherence.py --check
sh scripts/tests/test_version_coherence.sh
python3 scripts/check_lock_coherence.py --check
sh scripts/tests/test_lock_coherence.sh
python3 scripts/check_release_state_docs.py --check
sh scripts/tests/test_release_state_docs.sh
./scripts/check_release_tag_version.sh
RUST_TEST_THREADS=4 ./scripts/check.sh
```

## Acceptance criteria

1. Every first-party version declaration and intra-workspace requirement is
   `0.2.2`; the four lockfiles agree; version and lock coherence pass.
2. Current-release documentation states `v0.2.2` only once it is published;
   before that it states `v0.2.1` accurately.
3. `docs/release-notes-v0.2.2.md` records the changes, the unchanged
   contracts, the distribution list, and the dependency versions.
4. The full local gate and exact-head hosted CI are green on the preparation
   candidate.
5. Pre-tag dispatch and the tag-triggered release are each green on all seven
   jobs, on the same candidate the tag points to.
6. All eight crates are published at `0.2.2` on crates.io in dependency
   order, and a clean-cache CLI install reports `0.2.2`.
7. The GitHub Release contains five binaries and five sidecars whose SHA-256
   values match their sidecars, all from the tag run.
8. The release-preparation commit (`065898c..0a57084`) changes no Rust source,
   and the shipped native route set, fault semantics, RNG vectors, Scenario
   semantics, Toxiproxy fault profiles, artifact targets, and budget thresholds
   are unchanged. The only contract additions are the control-plane hardening's
   optional `[admin].allowed_hosts` key and the `invalid_host`,
   `invalid_origin`, and `unsupported_media_type` error codes.

## Scope correction (recorded before closure)

This plan was registered on the premise that the `main` delta since `v0.2.1`
contained only M066–M068 plus the dependency refresh. That premise was wrong:
the control-plane exposure/authentication and qualification-tooling hardening
had already merged as `97d18cf` (PR #75, 2026-11-18), before the M066–M068
merge `065898c`. A `v0.2.2` cut from `main` therefore ships that hardening,
so the original criterion 8 ("no Rust runtime, protocol, schema, RNG, Scenario,
OpenAPI, fault-semantic, Toxiproxy-profile, artifact-target, or
budget-threshold change is present") could not be met as written and did not
describe the candidate. Criterion 8 was amended to the verified diff facts
before closure, and the published release notes were corrected to describe the
shipped content. No artifact, tag, package version, or publication result
changed; this is a documentation and planning correction.

## Stop conditions

- Any version-coherence, lock-coherence, or release-tag/version failure stops
  the release before tagging.
- A red pre-tag dispatch stops the tag; a red tag run stops publication.
- A published version is never re-published or silently replaced; a defect after
  publication requires a new patch milestone.

## Closure evidence

The closure record under `plans/closure/` must include: the exact candidate
SHA and exact hosted run IDs for ordinary CI, the pre-tag dispatch, and the
tag-triggered release; the annotated tag object and its peeled candidate; the
crates.io publication result for all eight crates in order; the GitHub Release
asset inventory with per-asset SHA-256 values; the clean-cache install result;
the version/lock coherence transcripts; the `v0.2.1..0a57084` diff inventory
that establishes exactly which source changed since the previous release; and
confirmation that M069's own preparation commit changes no runtime, protocol,
or threshold behavior.

## Follow-on rules

M069 activates no successor. Any future feature, patch release, dependency
migration, language publication, or runtime work requires a new evidence-backed
milestone registered in `plans/registry.md`.
