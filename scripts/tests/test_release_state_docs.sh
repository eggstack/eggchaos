#!/usr/bin/env sh
set -eu

fail() { echo "FAIL: $1" >&2; exit 1; }

REPO_ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
GUARD="$REPO_ROOT/scripts/check_release_state_docs.py"
WORKFLOW="$REPO_ROOT/.github/workflows/ci.yml"
CHECK_SH="$REPO_ROOT/scripts/check.sh"
[ -f "$GUARD" ] || fail "missing guard: $GUARD"

python3 "$GUARD" --fixture || fail "fixture self-test failed"

python3 "$GUARD" --check || fail "real-tree --check failed"

python3 - "$GUARD" <<'PY' || exit 1
import sys
from pathlib import Path
sys.path.insert(0, str(Path(sys.argv[1]).parent))
import check_release_state_docs as csrd
import tempfile

def run_with(text_overrides):
    with tempfile.TemporaryDirectory() as tmp:
        base = Path(tmp)
        # Mirror the docs the guard reads.
        for rel in (
            "plans/registry.md",
            "README.md",
            "SECURITY.md",
            "docs/release-notes-v0.2.0.md",
            "docs/release-notes-v0.2.1.md",
            "docs/release-notes-v0.2.2.md",
            "architecture/overview.md",
            "architecture/tooling-distribution.md",
            ".github/workflows/release.yml",
        ):
            target = base / rel
            target.parent.mkdir(parents=True, exist_ok=True)
            if rel in text_overrides:
                target.write_text(text_overrides[rel], encoding="utf-8")
            else:
                # Use the real-repo copy so must_be_present checks have
                # a baseline to compare against; the override injects the
                # specific drift class.
                src = csrd.REPO_ROOT / rel
                target.write_text(src.read_text(encoding="utf-8"), encoding="utf-8")
        statuses = csrd.parse_registry_milestone_status(
            (base / "plans" / "registry.md").read_text(encoding="utf-8")
        )
        return csrd.evaluate(statuses, root=base)

cases = [
    ("SECURITY.md pre-publication row reintroduced",
     lambda text: text.__setitem__("SECURITY.md", "| v0.1.x  | Supported until v0.2.0 is published |\n")
                  or text.__setitem__("SECURITY.md", "| v0.1.x  | Supported until v0.2.0 is published |\n"),
     "SECURITY.md"),
    ("release notes still say M058 is ready",
     lambda text: text.__setitem__("docs/release-notes-v0.2.0.md",
        "M058 is ready. Publication requires an annotated `v0.2.0` tag.\n"),
     "docs/release-notes-v0.2.0.md"),
    ("overview still says M058 blocked on M059",
     lambda text: text.__setitem__("architecture/overview.md",
        "M059 ready as the pre-v0.2.0 hardening corrective; M058 publication blocked on M059.\n"),
     "architecture/overview.md"),
    ("tooling-distribution reverted to `npm install`",
     lambda text: text.__setitem__("architecture/tooling-distribution.md",
        "Unconditional `npm install` if needed.\n"),
     "architecture/tooling-distribution.md"),
    ("tooling-distribution reverted to crate-root allow(unsafe_code)",
     lambda text: text.__setitem__("architecture/tooling-distribution.md",
        "Asserts `allow(unsafe_code)` in `lib.rs`.\n"),
     "architecture/tooling-distribution.md"),
    ("release.yml retains the M058-blocked comment",
     lambda text: text.__setitem__(".github/workflows/release.yml",
        "name: release\n# M058 stays blocked until M059 closes\npermissions: contents: read\n"),
     ".github/workflows/release.yml"),
    ("v0.2.0 notes still claim to be current",
     lambda text: text.__setitem__("docs/release-notes-v0.2.0.md",
        "Status: **published**. `v0.2.0` is the current Eggchaos release. M058 closed the publication on `b6a277d`.\n"),
     "docs/release-notes-v0.2.0.md"),
    ("README install command uses a superseded crate version",
     lambda text: text.__setitem__("README.md",
        "cargo install eggchaos-cli --version 0.2.0 --locked\n"),
     "README.md"),
    ("v0.2.1 notes still claim to be current",
     lambda text: text.__setitem__("docs/release-notes-v0.2.1.md",
        "Status: **published**. `v0.2.1` is the current Eggchaos release.\n"),
     "docs/release-notes-v0.2.1.md"),
    ("v0.2.2 notes still describe publication as future",
     lambda text: text.__setitem__("docs/release-notes-v0.2.2.md",
        "Status: **prepared**. Publication requires an annotated `v0.2.2` tag.\n"),
     "docs/release-notes-v0.2.2.md"),
]

for label, mutate_fn, doc in cases:
    overrides = {}
    mutate_fn(overrides)
    fails = run_with(overrides)
    drift_hits = [f for f in fails if f[0] == "drift" and doc in f[1]]
    assert drift_hits, f"{label}: expected drift hit on {doc}, got: {fails}"
print("deliberate-drift negative tests ok")
PY

grep -q "test_release_state_docs\.sh" "$CHECK_SH" \
    || fail "scripts/check.sh must invoke test_release_state_docs.sh"
[ -f "$WORKFLOW" ] || fail "missing workflow: $WORKFLOW"
if ! awk '
  /^  language-clients:$/ { in_job=1; next }
  /^  [a-zA-Z][a-zA-Z0-9_-]*:$/ { in_job=0 }
  in_job && /check_release_state_docs\.py --check/ { found=1; exit 0 }
  END { exit (found ? 0 : 1) }
' "$WORKFLOW"; then
  fail "language-clients job must invoke check_release_state_docs.py --check"
fi
if grep -q "^  release-state-docs:" "$WORKFLOW"; then
  fail "must not add a dedicated release-state-docs CI job"
fi

echo '{"release_state_docs":"pass"}'
