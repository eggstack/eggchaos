#!/usr/bin/env sh
# Full local gate: cheap stdlib/shell guards, then fmt/clippy/test/doc.
# Guard wiring is documented in architecture/tooling-distribution.md.
set -eu
sh scripts/tests/test_bench_provenance.sh
sh scripts/tests/test_planning_state.sh
sh scripts/tests/test_version_coherence.sh
sh scripts/tests/test_lint_inheritance.sh
sh scripts/tests/test_comment_style.sh
sh scripts/tests/test_lock_coherence.sh
sh scripts/tests/test_action_pins.sh
sh scripts/tests/test_ci_required_checks.sh
sh scripts/tests/test_datagram_budget.sh
sh scripts/tests/test_release_state_docs.sh
sh scripts/tests/test_release_tag_version.sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
cargo doc --workspace --all-features --no-deps
