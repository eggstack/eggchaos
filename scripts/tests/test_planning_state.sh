#!/usr/bin/env sh
set -eu

fail() { echo "FAIL: $1" >&2; exit 1; }

REPO_ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
GUARD="$REPO_ROOT/scripts/check_planning_state.py"
WORKFLOW="$REPO_ROOT/.github/workflows/ci.yml"
CHECK_SH="$REPO_ROOT/scripts/check.sh"
[ -f "$GUARD" ] || fail "missing guard: $GUARD"

python3 "$GUARD" --fixture || fail "fixture self-test failed"

python3 "$GUARD" --check || fail "real-tree --check failed"

python3 - "$GUARD" <<'PY' || exit 1
import sys
from pathlib import Path
sys.path.insert(0, str(Path(sys.argv[1]).parent))
import check_planning_state as cps
import tempfile

text = cps.REGISTRY_PATH.read_text(encoding="utf-8")
rows = cps.parse_registry(text)
errs = cps.validate(rows)
assert not errs, errs
expected = cps.generate_block(rows)
with tempfile.TemporaryDirectory() as tmp:
    doc = Path(tmp) / "doc.md"
    doc.write_text("# t\n\n" + expected, encoding="utf-8")
    assert cps.check_target(doc, expected), "fresh block must verify"
    import contextlib, io
    # Corrupt the highest-closed milestone token actually rendered in
    # the block (state-independent: hardcoding one milestone ID breaks
    # as soon as that milestone leaves the rendered state).
    highest = [r.milestone for r in rows if r.status == "closed"][-1]
    assert highest in expected, "highest closed milestone must be rendered"
    doc.write_text("# t\n\n" + expected.replace(highest, "M099", 1), encoding="utf-8")
    with contextlib.redirect_stderr(io.StringIO()):
        assert not cps.check_target(doc, expected), "stale block must fail"
print("deliberate-drift negative test ok")
PY

python3 - "$GUARD" <<'PY' || exit 1
import re
import shutil
import sys
import tempfile
from pathlib import Path

guard = Path(sys.argv[1]).resolve()
sys.path.insert(0, str(guard.parent))
import check_planning_state as cps

rows = cps.parse_registry(cps.REGISTRY_PATH.read_text(encoding="utf-8"))
assert rows, "registry must parse"

with tempfile.TemporaryDirectory() as tmp:
    plans = Path(tmp) / "plans"
    plans.mkdir()
    for p in cps.PLANS_DIR.iterdir():
        if p.is_file():
            shutil.copy2(p, plans / p.name)

    # The live tree must already agree with the registry.
    live = cps.validate(rows, plans_dir=plans)
    assert not live, f"live tree plan-header drift: {live}"

    # Drive one real plan header through each failure class.
    target = next(r for r in rows if r.status == "closed" and r.plan.endswith(".md"))
    victim = plans / target.plan
    original = victim.read_text(encoding="utf-8")

    def run():
        return cps.validate(rows, plans_dir=plans)

    def expect(kind, header, label):
        patched = re.sub(r"^Status:.*$", header, original, count=1, flags=re.M)
        assert patched != original, "status line not found in " + target.plan
        victim.write_text(patched, encoding="utf-8")
        try:
            errs = run()
        finally:
            victim.write_text(original, encoding="utf-8")
        hit = [e for e in errs if e.kind == kind and target.milestone in e.detail]
        assert hit, f"{label}: expected {kind} for {target.milestone}, got {errs}"
        assert not run(), f"{label}: guard must be clean once the header is restored"

    # Explanatory text after a valid status token is accepted.
    suffixed = re.sub(
        r"^Status:.*$",
        "Status: closed (evidence in `plans/closure/example-closure.md`)",
        original,
        count=1,
        flags=re.M,
    )
    victim.write_text(suffixed, encoding="utf-8")
    try:
        errs = run()
    finally:
        victim.write_text(original, encoding="utf-8")
    assert not errs, f"explanatory status suffix must be accepted, got {errs}"

    expect("plan-status-mismatch", "Status: ready", "registry closed / plan ready")
    expect("plan-status-mismatch", "Status: blocked", "registry closed / plan blocked")
    expect("plan-status-missing", "Depends on: M000", "missing status header")
    expect(
        "plan-status-duplicate",
        "Status: closed\nStatus: ready",
        "duplicate status headers",
    )
    expect("plan-status-unparseable", "Status: ~~frozen~~", "unparseable status header")

print("plan-header status agreement negative tests ok")
PY

grep -q "test_planning_state\.sh" "$CHECK_SH" \
  || fail "scripts/check.sh must invoke test_planning_state.sh"
[ -f "$WORKFLOW" ] || fail "missing workflow: $WORKFLOW"
if ! awk '
  /^  language-clients:$/ { in_job=1; next }
  /^  [a-zA-Z][a-zA-Z0-9_-]*:$/ { in_job=0 }
  in_job && /check_planning_state\.py --check/ { found=1; exit 0 }
  END { exit (found ? 0 : 1) }
' "$WORKFLOW"; then
  fail "language-clients job must invoke check_planning_state.py --check"
fi
if grep -q "^  planning-state:" "$WORKFLOW"; then
  fail "must not add a dedicated planning-state CI job"
fi

echo '{"planning_state":"pass"}'
