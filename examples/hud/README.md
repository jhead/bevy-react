# Player HUD

Click **+10 Score** or **Heal**. [The UI](ui/src/App.tsx) reads player stats with `useResource` and calls Rust through generated TypeScript functions.

![Player HUD](../../docs/media/hud.png)

## Run from the repository root

```sh
pnpm install --frozen-lockfile --ignore-scripts
pnpm --filter bevy-react build
pnpm --dir examples/hud/ui dev
```

In another terminal, run `cargo run -p hud`. To use an embedded UI instead, stop Vite and build the [release version](../../docs/BUILD.md).

```sh
pnpm --dir examples/hud/ui build
cargo run --release -p hud
```

[The host](src/main.rs) registers [the resource and commands](src/bridge_types.rs). Run `./scripts/generate-bridge-types.sh` after changing the schema and commit the updated [bindings](../../packages/bridge-types/src/). See [the data bridge guide](../../docs/BRIDGE.md).
