#!/usr/bin/env sh
# Qualify the opt-in post-v2.12 Toxiproxy profile against its pinned oracle.

set -eu

# Remove a stale oracle so the new process can bind the shared admin port.
pgrep -f 'toxiproxy-post-v2-12.*toxiproxy-server|toxiproxy-server.*-port 18748' 2>/dev/null \
  | xargs -r kill -9 2>/dev/null || true
sleep 1

cargo test -p eggchaos-toxiproxy --all-features >/dev/null

oracle="$(./scripts/fetch_toxiproxy_post_v2_12.sh --path-only 2>/dev/null || true)"
if [ -z "$oracle" ] || [ ! -x "$oracle" ]; then
  if [ "${EGGCHAOS_REQUIRE_POST_V2_12_ORACLE:-0}" = "1" ]; then
    echo '{"differential":"incomplete","oracle":"missing"}' >&2
    exit 1
  fi
  echo '{"differential":"incomplete","oracle":"missing"}'
  exit 0
fi
version="$( "$oracle" -version 2>&1 || true )"
case "$version" in
  *toxiproxy-server*) ;;
  *)
    if [ "${EGGCHAOS_REQUIRE_POST_V2_12_ORACLE:-0}" = "1" ]; then
      echo "post-v2.12 oracle version probe failed: $version" >&2
      exit 1
    fi
    echo '{"differential":"incomplete","oracle":"version-mismatch"}'
    exit 0
    ;;
esac
commit="40f7fd31bee529d824116bd2a11a9e3425e904ec"
oracle_record="$(./scripts/fetch_toxiproxy_post_v2_12.sh)"
echo "$oracle_record"

log_file="$(mktemp "${TMPDIR:-/tmp}/eggchaos-post-v212.XXXXXX")"
cleanup() { rm -f "$log_file"; }
trap cleanup EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM
chmod 600 "$log_file"
TOXIPROXY_POST_V2_12_SERVER="$oracle" \
TOXIPROXY_POST_V2_12_COMMIT="$commit" \
EGGCHAOS_REQUIRE_POST_V2_12_ORACLE=1 \
EGGCHAOS_POST_V2_12_GO_TOOLCHAIN="${EGGCHAOS_POST_V2_12_GO_TOOLCHAIN:-go1.23.0}" \
  cargo test -p eggchaos-toxiproxy --all-features --test post_v212_differential -- --nocapture \
  > "$log_file" 2>&1 || { tail -40 "$log_file" >&2; exit 1; }
grep -q 'DIFFERENTIAL_SUMMARY.*"failed":0' "$log_file" \
  || { echo "post-v2.12 differential failed" >&2; tail -20 "$log_file" >&2; exit 1; }
echo '{"translation":"pass","differential":"pass"}'
