# Code style and comments

Part of [Eggchaos architecture overview](overview.md) (item 11).

Eggchaos follows the [Rust style guide](https://doc.rust-lang.org/style-guide/index.html) and `rustfmt` defaults. This file is the single authority for source comment style; `scripts/check_comment_style.py` enforces the mechanical rules.

## Comments

Comments explain non-obvious **why**, not what. Code should read on its own.

- Public items keep concise rustdoc: a one-line summary plus only the contract a caller cannot infer (units, invariants, error conditions, boundedness).
- Private items are documented only when an invariant is non-obvious.
- Inline comments are reserved for non-obvious ordering, concurrency, safety, performance, determinism, or protocol constraints. Prefer one short sentence. A comment block stays at most 8 lines and wraps at 100 columns (URL-carrying lines are exempt from the width check).
- Do not add line-by-line narration, section banners, or comments that restate the next line or function name.
- Do not reference planning artifacts (`M###`, `ADR ###`, `WP#`, `plans/`, `closure/`) or keep historical notes ("now", "previously", "corrective"). Rationale belongs in `architecture/` or `docs/`; link a stable document only when it materially helps.
- Protocol/RFC references are welcome as one line with a link and a short explainer.
- Never leave commented-out code. Delete it; version control keeps history.
- Never append a second explanation to an old comment. When behavior changes, update or delete the old comment in the same change.
- Tests: names carry intent; keep only a terse non-obvious reason when essential. Scripts and workflows follow the same rules in `#` comments and Python docstrings; module docstrings stay to a few lines.

## Enforcement

`python3 scripts/check_comment_style.py --check` rejects planning references, comment blocks over 8 lines, full-line comments over 100 columns, banner comments, and trailing whitespace on comment lines across Rust, Python, shell, TypeScript/JavaScript, workflow, and TOML/YAML files. It runs in `scripts/check.sh` and the `language-clients` CI job; `scripts/tests/test_comment_style.sh` covers the fixture, a negative case, and the wiring.

Formatting and lints remain governed by `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets --all-features -- -D warnings`. Workspace lints stay opt-in via `[lints] workspace = true`, with `unsafe_code = "forbid"`.
