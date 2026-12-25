# M070 — Code Comment House Style and Repository-Wide Reduction

Status: active

Depends on: M069 closed; 2026-12-24 code-quality review
Role: comment house style, mechanical guard, and repository-wide comment/planning-artifact reduction; no behavior change
Registration baseline: `a58166f2dd5a92f5c9692f5ccae93809b0173442` (`main`)

## Objective

1. Replace the verbose, planning-referenced comment corpus with minimal Rust-standard comments that explain non-obvious *why* only.
2. Remove all planning artifacts from source comments: milestone IDs, ADR references, work-package tags, plan/closure paths, historical append-only notes, and line-by-line narration.
3. Codify the house style in one authority document (`architecture/code-style.md`) linked from `AGENTS.md` and the architecture overview.
4. Enforce the mechanical rules with a stdlib-only guard (`scripts/check_comment_style.py`) wired into `scripts/check.sh` and the `language-clients` CI job, with a fixture/negative/wiring regression test.
5. Reduce comment volume across Rust crates, scripts, benchmarks, fuzz targets, bindings, qualification, and workflow/config files without changing executable code, public API behavior, or performance.

M070 is comment-only for source files. Any behavior/API change belongs in M071 or a separate plan.

## Research baseline

At the registration baseline the workspace held roughly 4,778 `//` comment lines and 3,406 rustdoc lines across 46k lines of Rust, plus planning references in tests, scripts, and workflows. Comments repeatedly carried `M###`, `ADR ###`, `WP#`, `plans/`, and closure references; many restated code or grew append-only historical narratives. A review pass across all crates confirmed the bloat is repository-wide rather than isolated to one module.

## Scope

### In scope

1. `architecture/code-style.md`: concise comment rules, Rust style-guide and rustfmt/clippy authority, enforcement description.
2. `scripts/check_comment_style.py` + `scripts/tests/test_comment_style.sh`: guard for planning references, comment-block length (8 lines), full-line comment width (100 columns, URL-carrying lines exempt), banner comments, and trailing whitespace on comment lines across `.rs`, `.py`, `.sh`, `.ts`, `.js`, `.yml`, `.yaml`, and `.toml`.
3. Wiring: add the test to `scripts/check.sh` and the bare guard to the `language-clients` job in `.github/workflows/ci.yml`; update `AGENTS.md`, `architecture/overview.md`, and `architecture/tooling-distribution.md`.
4. Per-file, judgment-based comment cleanup in every Rust crate (core, experiment, protocol, server, cli, toxiproxy, eggfetch, embed), benchmarks, fuzz, `bindings/`, `qualification/`, `scripts/`, and `.github/` plus root config comments.
5. Preserve concise public rustdoc required by `missing_docs`, preserve narrow `#[allow(...)]` attributes, and keep test names as intent carriers.

### Non-goals

- no executable code, string literal, attribute, import, API, or test-logic change;
- no formatter/linter rule changes beyond the new comment guard;
- no removal of `#[allow(...)]` attributes (M071 owns code-quality cleanup);
- no rewrite of architecture/user docs outside the referenced status/pointer updates;
- no planning-state or release-authority rewrites beyond registering M070/M071.

## Affected surfaces

- `architecture/code-style.md`, `architecture/overview.md`, `architecture/tooling-distribution.md`, `AGENTS.md`;
- `scripts/check_comment_style.py`, `scripts/tests/test_comment_style.sh`, `scripts/check.sh`, `.github/workflows/ci.yml`;
- all source/test/script/config files with comments (`.rs`, `.py`, `.sh`, `.ts`, `.js`, `.yml`, `.yaml`, `.toml`);
- `plans/registry.md`, this plan, generated planning-state blocks, and a closure record under `plans/closure/`.

## Ordered work packages

### WP1 — House style and guard

1. Write `architecture/code-style.md` and link it from `AGENTS.md` and the deep-dive index.
2. Implement `scripts/check_comment_style.py` with a fixture covering every rule class and file type.
3. Add `scripts/tests/test_comment_style.sh` (fixture, real-tree check, negative case, `check.sh`/CI wiring).
4. Wire the test into `scripts/check.sh` and the guard into `language-clients`; update command/catalog docs.

### WP2 — Rust comment reduction

1. Clean core, experiment, and protocol (src + tests).
2. Clean server runtime production, server non-runtime modules, and server test files.
3. Clean cli, toxiproxy, eggfetch, embed, benchmarks, fuzz, python-native, python-client, typescript-client, and qualification.
4. Verify comment-only diffs: no executable line changed; inspect borderline retained comments.

### WP3 — Scripts and config comment reduction

1. Clean existing `scripts/*.sh`, `scripts/tests/*.sh`, and `scripts/*.py` headers/docstrings/inline comments without touching embedded fixture strings or logic.
2. Clean `.github/` workflow/dependabot comments and root YAML/TOML comments; keep trailing pinned-action version comments intact.

### WP4 — Verification and closure

1. Run the guard fixture, negative test, and full `--check` until clean.
2. Run `./scripts/check.sh` on the exact candidate; verify planning guards and fmt/clippy/tests/doc.
3. Record comment-volume before/after counts and confirm code lines unchanged.
4. Run hosted CI on the candidate and write the closure record.

## Invariants and failure semantics

- Comment-only edits must leave executable code, string literals, attributes, and test behavior byte-identical.
- Public rustdoc remains sufficient for `missing_docs = warn`; clippy with `-D warnings` stays green.
- No planning artifact (`M###`, `ADR ###`, `WP#`, `plans/`, `closure/`) remains in comments or docstrings; code constants/strings remain untouched.
- The guard fails closed on all rule classes; removing either `check.sh` or CI wiring trips `test_comment_style.sh`.
- No behavior or performance regression is possible from comment-only source edits; the full gate proves compilation/tests/docs.

## Test commands

```sh
python3 scripts/check_comment_style.py --fixture
python3 scripts/check_comment_style.py --check
sh scripts/tests/test_comment_style.sh
./scripts/check.sh
```

## Acceptance criteria

1. House style is codified in `architecture/code-style.md`, linked from `AGENTS.md` and the overview deep-dive index.
2. `check_comment_style.py` + its regression test exist, pass, and are wired into both `scripts/check.sh` and the `language-clients` CI job; no dedicated CI job is added.
3. Comment reduction is applied across all listed Rust crates, scripts, benchmarks, fuzz, bindings, qualification, and workflow/config comments.
4. Planning references and append-only historical comment narratives are gone from source comments; concise public rustdoc remains.
5. The diff is comment/blank-line-only for comment-only files; `git diff` shows no executable code changes.
6. Full local gate is green on the exact candidate; hosted CI is green before closure.

## Stop conditions

- Stop if satisfying the guard requires editing executable code or string literals in a comment-cleanup pass; escalate that change to M071.
- Stop if public docs are removed enough to fail `missing_docs` or docs checks; restore concise docs.
- Stop if the guard produces false positives on legitimate code (e.g., `M###` inside string literals); fix the lexer rather than weakening the rule.
- Do not close without a clean real-tree guard run, full gate, and hosted candidate evidence.

## Closure evidence

The closure record must include:

- comment-line counts by crate/area before and after, plus planning-reference counts;
- guard fixture/negative/wiring output and real-tree `--check` output;
- proof of comment-only diffs (no non-comment lines changed in source);
- full local gate output and hosted CI run ID on the exact candidate;
- list of docs/wiring updates and confirmation no dedicated CI job was added.

## Follow-on rules

Future edits keep comments minimal per `architecture/code-style.md`; the guard stays in `check.sh` and `language-clients`. If a comment needs to explain a long design rationale, put it in the appropriate `architecture/` or `docs/` document and keep at most a short pointer in code. Never reintroduce milestone/ADR/WP/plan references in source comments.
