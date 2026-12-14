# Testing

Run commands from the repository root with the [supported toolchains](BEVY_VERSION.md). The workspace shares one Rust lockfile and one pnpm lockfile. By default, Cargo selects the plugin crate. Use `-p` to select an example.

## Start with the full UI path

```sh
./scripts/demo-smoke.sh
```

This headless script installs locked dependencies, builds and tests the TypeScript renderer, builds all five example UIs and runs [the production bundle tests](../plugin/tests/production_readiness.rs). They mount actual JavaScript modules in Boa, exercise two independent bundles and check a late-mounted HUD through both render paths. The script also starts a temporary loopback Vite server and checks that the demo remounts twice on a single WebSocket connection.

The built-bundle tests are ignored during normal `cargo test` runs because the generated JavaScript is absent from a fresh checkout. Once the bundles exist, rerun them directly with the following command.

```sh
cargo test --locked -p bevy_react --features binary_ops --test production_readiness -- --ignored
```

Synthetic clicks enter the event queue after picking. Use [interactive checks](DEMO_SMOKE.md) for real input, visual output and performance.

## Rust checks

```sh
cargo fmt --all --check
cargo test --locked -p bevy_react
cargo test --locked -p bevy_react --no-default-features
cargo test --locked -p bevy_react --all-features
cargo clippy --locked -p bevy_react --all-features --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --locked -p bevy_react --all-features --no-deps
cargo test --locked -p hud
```

The default test command includes doctests. The HUD tests verify that the TypeScript bindings match the Rust source. [Regenerate](BRIDGE.md#generate-typescript-bindings) them after a schema change.

After building the example UIs, check release compilation with `cargo check --locked --workspace --release`. Checking the packaged crate with `cargo package --locked -p bevy_react` expects a clean working tree.

## TypeScript checks

```sh
pnpm install --frozen-lockfile --ignore-scripts
pnpm --filter bevy-react build
pnpm --filter bevy-react test
pnpm --filter "./examples/*/ui" run build
```

The [Vitest suites](../packages/bevy-react/tests/) exercise the reconciler against mocked host functions, the protocol codec, bridge calls, text editing and style field names. Use [style contract tests](../plugin/tests/style_contract.rs) for the Bevy components created by the renderer. Use the built-bundle tests above for behavior that crosses the JavaScript and Rust boundary.

## WebAssembly

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.106 --locked --debug
CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER=wasm-bindgen-test-runner cargo test --locked -p bevy_react --target wasm32-unknown-unknown --no-default-features --features fetch --test wasm
```

## Continuous integration

The [workflow](../.github/workflows/ci.yml) runs on pull requests and pushes to `main`, and can be started manually.

| Job | Coverage |
| --- | --- |
| Native | Rust stable on Linux, macOS and Windows, plus Rust 1.90 and the no-default-features configuration on Linux |
| Quality | Workspace formatting, all-feature Clippy, strict Rust docs, tests and packaged crate verification |
| WASM | Fetch-enabled cross-build and Node execution of timers, cancellation and shutdown |
| Renderer | Headless production and Vite smoke tests plus an isolated npm consumer on React 19.1 |
| Examples | Built UIs, HUD binding freshness and embedded release hosts |
