#!/usr/bin/env bash
# Headless integration test, including the production bundles. No display required.
set -euo pipefail
cd "$(dirname "$0")/.."
pnpm install --frozen-lockfile --ignore-scripts
pnpm --filter bevy-react build
pnpm --filter bevy-react test
pnpm --filter './examples/*/ui' run build
cargo test --locked -p bevy_react --features binary_ops --test production_readiness -- --ignored
(cd examples/demo/ui && node smoke.mjs)
