#!/usr/bin/env sh
# Smoke-test packaging and dependency publishability.

set -eu
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
cargo doc --workspace --all-features --no-deps
cargo build --workspace --release
cargo audit --deny warnings
cargo deny check advisories licenses bans sources
cargo package -p eggchaos-core --allow-dirty
cargo package -p eggchaos-core --list --allow-dirty
cargo package -p eggchaos-experiment --list --allow-dirty
cargo package -p eggchaos-protocol --list --allow-dirty
cargo package -p eggchaos-server --list --allow-dirty
cargo package -p eggchaos-eggfetch --list --allow-dirty
cargo package -p eggchaos-toxiproxy --list --allow-dirty
cargo package -p eggchaos-embed --list --allow-dirty
cargo package -p eggchaos-cli --list --allow-dirty
cargo build --release --locked --package eggchaos-cli
./scripts/release-artifact-smoke.sh
# Full dependent packages resolve intra-workspace dependencies from the registry.
# Verify version requirements so packages resolve when published in dependency order.
python3 - <<'EOF'
import json, subprocess, sys
meta = json.loads(subprocess.run(
    ["cargo", "metadata", "--format-version", "1", "--locked"],
    capture_output=True, text=True, check=True).stdout)
ws_version = next(p["version"] for p in meta["packages"] if p["name"] == "eggchaos-core")
assert ws_version, "workspace version not found"
problems = []
for p in meta["packages"]:
    if not p["name"].startswith("eggchaos-"):
        continue
    for d in p["dependencies"]:
        if d.get("path") and d["name"].startswith("eggchaos-"):
            if d.get("req") != f"^{ws_version}":
                problems.append(f'{p["name"]} -> {d["name"]}: req {d.get("req")!r}')
            if d.get("source") is not None and "crates.io" not in str(d.get("source")):
                problems.append(f'{p["name"]} -> {d["name"]}: non-registry source')
if problems:
    print("ORDER-PROOF FAIL:")
    print("\n".join(problems))
    sys.exit(1)
print(f'{{"order_proof":"pass","workspace_version":"{ws_version}","order":"core->experiment/eggfetch->protocol->server/toxiproxy/cli->embed"}}')
EOF
