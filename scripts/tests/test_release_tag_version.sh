#!/usr/bin/env sh
set -eu

fail() { echo "FAIL: $1" >&2; exit 1; }

REPO_ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
GUARD="$REPO_ROOT/scripts/check_release_tag_version.sh"
WORKFLOW="$REPO_ROOT/.github/workflows/release.yml"
[ -f "$GUARD" ] || fail "missing guard: $GUARD"
[ -f "$WORKFLOW" ] || fail "missing workflow: $WORKFLOW"

WS_VERSION=$(python3 -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["workspace"]["package"]["version"])')
[ -n "$WS_VERSION" ] || fail "cannot read workspace version"

env -u GITHUB_REF_TYPE -u GITHUB_REF_NAME sh "$GUARD" >/dev/null \
  || fail "non-tag run must pass on a coherent tree"

GITHUB_REF_TYPE=tag GITHUB_REF_NAME="v$WS_VERSION" sh "$GUARD" >/dev/null \
  || fail "matching tag v$WS_VERSION must pass"

if GITHUB_REF_TYPE=tag GITHUB_REF_NAME="v9.9.9" sh "$GUARD" >/dev/null 2>&1; then
  fail "mismatched tag v9.9.9 must fail against workspace $WS_VERSION"
fi

if GITHUB_REF_TYPE=tag GITHUB_REF_NAME="9.9.9" sh "$GUARD" >/dev/null 2>&1; then
  fail "mismatched bare tag 9.9.9 must fail against workspace $WS_VERSION"
fi

job_block_has() {
  awk -v job="^  $2:$" '
    $0 ~ job { in_job=1; next }
    in_job && /^  [a-zA-Z][a-zA-Z0-9_-]*:$/ { in_job=0 }
    in_job && $0 ~ "'"$3"'" { found=1; exit 0 }
    END { exit (found ? 0 : 1) }
  ' "$1"
}

job_block_lacks() {
  awk -v job="^  $2:$" '
    $0 ~ job { in_job=1; next }
    in_job && /^  [a-zA-Z][a-zA-Z0-9_-]*:$/ { in_job=0 }
    in_job && $0 ~ "'"$3"'" { found=1; exit 0 }
    END { exit (found ? 0 : 1) }
  ' "$1" && return 1
  return 0
}

assert_structural() {
  wf="$1"

  count=$(grep -c '^  release-contract:$' "$wf" || true)
  [ "$count" = "1" ] \
    || fail "$wf must declare exactly one release-contract: job (found $count)"

  job_block_has "$wf" "release-contract" "check_release_tag_version\.sh" \
    || fail "$wf release-contract job must invoke scripts/check_release_tag_version.sh"

  if job_block_has "$wf" "release-contract" "^    needs:"; then
    fail "$wf release-contract job must not declare a needs: dependency"
  fi

  job_block_has "$wf" "qualify" "needs:.*release-contract" \
    || fail "$wf qualify job must declare needs: release-contract"

  job_block_has "$wf" "artifacts" "needs:.*release-contract" \
    || fail "$wf artifacts job must declare needs: release-contract"

  count=$(grep -c "check_release_tag_version\.sh" "$wf" || true)
  [ "$count" = "1" ] \
    || fail "$wf must invoke check_release_tag_version.sh exactly once (found $count)"

  job_block_has "$wf" "artifacts" "GITHUB_REF_NAME#v" \
    || fail "$wf artifacts job must continue to derive artifact names from the tag"

  for pattern in "cargo publish" "gh release create" "create-release" "action-gh-release" "git tag "; do
    if grep -q "$pattern" "$wf"; then
      fail "$wf must not contain automated release action: $pattern"
    fi
  done
}

assert_structural "$WORKFLOW"

mutate_and_check() {
  case_name="$1"; mutation="$2"
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT INT TERM HUP
  cp "$WORKFLOW" "$tmp/release.yml"
  # shellcheck disable=SC2086
  sed -i.bak "$mutation" "$tmp/release.yml"
  rm -f "$tmp/release.yml.bak"
  set +e
  (
    set -eu
    WORKFLOW="$tmp/release.yml"
    assert_structural "$WORKFLOW"
  ) >/dev/null 2>"$tmp/err"
  status=$?
  set -e
  trap - EXIT INT TERM HUP
  rm -rf "$tmp"
  if [ "$status" -eq 0 ]; then
    fail "negative test must reject mutation: $case_name"
  fi
  printf '  ok: negative test rejected %s\n' "$case_name"
}

mutate_and_check "release-contract job removed" \
  '/^  release-contract:$/,/^  [a-zA-Z][a-zA-Z0-9_-]*:$/d'

mutate_and_check "artifacts missing needs: release-contract" \
  "/    needs: \\[release-contract\\]/d"

mutate_and_check "qualify missing needs: release-contract" \
  "/    needs: \\[release-contract\\]/d"

mutate_and_check "release-contract gained a needs: dependency" \
  "/^    runs-on: ubuntu-latest\$/i\\
    needs: [something-else]"

mutate_and_check "guard script invoked twice" \
  "/^      - run: cargo install cargo-deny/a\\
      - run: ./scripts/check_release_tag_version.sh"

echo '{"release_tag_version_guard":"pass","release_workflow_gate":"pass"}'
