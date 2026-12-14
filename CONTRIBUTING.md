# Contributing

Start with [the demo](examples/demo/) or [the architecture guide](docs/ARCHITECTURE.md). Use the repository root for these commands.

## Local setup

Install Rust 1.90 or newer with rustfmt and Clippy, Node.js 22.12+ and pnpm 10. Linux builds of the graphical examples need [Bevy's platform dependencies](https://github.com/bevyengine/bevy/blob/v0.17.3/docs/linux_dependencies.md).

```sh
pnpm install --frozen-lockfile --ignore-scripts
pnpm --filter bevy-react build
pnpm --filter bevy-react test
cargo test --locked -p bevy_react
```

Use `pnpm --filter bevy-react dev` to rebuild the shared renderer as you edit it. To try a change in a game window, follow [Examples](docs/EXAMPLES.md). For a headless check of the built bundles, run `./scripts/demo-smoke.sh`.

## Where code lives

| Directory | Purpose |
| --- | --- |
| [plugin/src/react](plugin/src/react/) | Bevy systems, rendering, input, styles and bridge |
| [plugin/src/js](plugin/src/js/) and [js_bevy](plugin/src/js_bevy/) | Boa runtime and Bevy integration |
| [packages/bevy-react](packages/bevy-react/) | React reconciler, components and TypeScript hooks |
| [packages/bridge-types](packages/bridge-types/) | Generated HUD bindings |
| [examples](examples/) | Paired Rust and TypeScript apps |

## Before submitting a change

- Add a regression test for the behavior. For a style change, check creation, updates and clearing a property against Bevy components.
- Update the relevant guides and API docs. Run `./scripts/generate-bridge-types.sh` for HUD schema changes.
- Run [the relevant checks](docs/TESTING.md), including `cargo fmt --all --check`. Commit dependency lockfile updates when dependencies change.
- Describe the change, tested platforms and any remaining limitations. For visual changes, include screenshots or steps to reproduce in an example.

The project is [MIT licensed](LICENSE). Contributions use the same license.
