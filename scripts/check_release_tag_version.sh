#!/usr/bin/env sh
# Require release tags to match the workspace package version.

set -eu

REPO_ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)

fail() { echo "FAIL: $1" >&2; exit 1; }

# Ordinary manifest coherence always applies, tag or not.
python3 "$REPO_ROOT/scripts/check_version_coherence.py" --check \
  || fail "manifest version coherence failed"

ws_version=$(python3 -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["workspace"]["package"]["version"])' ) || fail "cannot read workspace version"
[ -n "$ws_version" ] || fail "empty workspace version"

ref_type="${GITHUB_REF_TYPE:-}"
ref_name="${GITHUB_REF_NAME:-}"

if [ "$ref_type" = "tag" ]; then
  tag_version=$(printf '%s' "$ref_name" | sed 's/^v//')
  if [ "$tag_version" != "$ws_version" ]; then
    fail "tag/package version mismatch: tag ${ref_name} (version ${tag_version}) != workspace version ${ws_version}"
  fi
  printf '%s\n' "{\"tag_version_check\":\"pass\",\"tag\":\"$ref_name\",\"workspace_version\":\"$ws_version\"}"
else
  printf '%s\n' "{\"tag_version_check\":\"skip-no-tag\",\"ref_type\":\"$ref_type\",\"ref_name\":\"$ref_name\",\"workspace_version\":\"$ws_version\"}"
fi
