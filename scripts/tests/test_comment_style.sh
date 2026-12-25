#!/usr/bin/env sh
# Comment-style guard regression.
# Proves the fixture and real-tree check pass, a bad tree fails, and the
# check.sh + language-clients wiring stays intact.
set -eu

fail() { echo "FAIL: $1" >&2; exit 1; }

REPO_ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
GUARD="$REPO_ROOT/scripts/check_comment_style.py"
WORKFLOW="$REPO_ROOT/.github/workflows/ci.yml"
CHECK_SH="$REPO_ROOT/scripts/check.sh"
[ -f "$GUARD" ] || fail "missing guard: $GUARD"

python3 "$GUARD" --fixture || fail "fixture self-test failed"
python3 "$GUARD" --check || fail "real-tree --check failed"

python3 - "$GUARD" <<'PY' || exit 1
import sys
import tempfile
from pathlib import Path
sys.path.insert(0, str(Path(sys.argv[1]).parent))
import check_comment_style as ccs
with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    (root / "good.rs").write_text("/// Summary.\npub fn good() {}\n", encoding="utf-8")
    assert ccs.check_tree(root) == []
    (root / "bad.rs").write_text("// M059 old note.\npub fn bad() {}\n", encoding="utf-8")
    assert any("milestone-reference" in e for e in ccs.check_tree(root))
print("comment-style negative test ok")
PY

grep -q "test_comment_style\.sh" "$CHECK_SH" \
  || fail "scripts/check.sh must invoke test_comment_style.sh"
[ -f "$WORKFLOW" ] || fail "missing workflow: $WORKFLOW"
if ! awk '
  /^  language-clients:$/ { in_job=1; next }
  /^  [a-zA-Z][a-zA-Z0-9_-]*:$/ { in_job=0 }
  in_job && /check_comment_style\.py --check/ { found=1; exit 0 }
  END { exit (found ? 0 : 1) }
' "$WORKFLOW"; then
  fail "language-clients job must invoke check_comment_style.py --check"
fi
if grep -q "^  comment-style:" "$WORKFLOW"; then
  fail "must not add a dedicated comment-style CI job"
fi

echo '{"comment_style":"pass"}'
