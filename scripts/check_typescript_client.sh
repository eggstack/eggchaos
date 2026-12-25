#!/usr/bin/env sh
# Typecheck, build, and test the TypeScript client.

set -eu
python3 scripts/sync_sdk_contract.py
git diff --exit-code -- bindings/_contract/operations.json \
  bindings/python-client/eggchaos_client/_generated.py \
  bindings/typescript-client/src/generated.ts
# Install from the lockfile without lifecycle scripts so stale dependencies cannot shadow it.
(cd bindings/typescript-client && npm ci --ignore-scripts --no-audit --no-fund)
(cd bindings/typescript-client && ./node_modules/.bin/tsc --noEmit)
(cd bindings/typescript-client && ./node_modules/.bin/tsc)
(cd bindings/typescript-client && node --test dist/tests/contract.test.js dist/tests/cross_language.test.js)
echo '{"typescript_client":"pass"}'
