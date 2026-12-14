# Add React to a Bevy game

The Rust plugin and TypeScript renderer work together. Use the same repository revision for both. For a running example, start with [the demo](../examples/demo/).

## 1. Install the renderer

Use Rust 1.90 or newer, Node.js 22.12 or newer, and pnpm 10. The examples use Bevy 0.17.3. On Linux, install the [system packages needed by Bevy](https://github.com/bevyengine/bevy/blob/v0.17.3/docs/linux_dependencies.md).

From the root of this checkout, build the TypeScript package once.

```sh
pnpm install --frozen-lockfile --ignore-scripts
pnpm --filter bevy-react build
```

The remaining steps assume two sibling directories, `bevy-react/` and `game/`. Your Rust project lives in `game/` and a Vite React TypeScript project lives in `game/ui/`.

In `game/Cargo.toml`, add these dependencies to the existing dependency table.

```toml
[dependencies]
bevy = "0.17.3"
bevy_react = { path = "../bevy-react/plugin" }
```

From `game/ui/`, link the renderer and install a matching React version.

```sh
pnpm add react@^19.1.0 bevy-react@link:../../bevy-react/packages/bevy-react
```

For a workspace dependency, use `"bevy-react": "workspace:*"` if the renderer belongs to your pnpm workspace. Configure Vite with `resolve: { dedupe: ["react"] }` to keep the reconciler and hooks on the same React instance. The [demo Vite config](../examples/demo/ui/vite.config.ts) is a complete example.

## 2. Export a UI

Replace `game/ui/src/main.tsx` with a module that exports the result of `createBevyApp`. Render text through `Text` and use `style` props for layout. Boa has no DOM or browser stylesheet engine.

```tsx
import { useState } from "react";
import { Button, Node, Text, createBevyApp } from "bevy-react";

function App() {
  const [count, setCount] = useState(0);
  return (
    <Node style={{ flexDirection: "column", padding: 20, gap: 12 }}>
      <Text style={{ fontSize: 24, color: "white" }}>Count: {count}</Text>
      <Button
        style={{ padding: 12, backgroundColor: "#244363" }}
        onClick={() => setCount(c => c + 1)}
      >
        <Text>Increment</Text>
      </Button>
    </Node>
  );
}

export default createBevyApp(<App />);
```

## 3. Mount the UI

In `game/src/main.rs`, add the JavaScript runtime and React plugin, then spawn a root. Reuse an existing UI camera if your game already has one.

```rust
use bevy::prelude::*;
use bevy_react::{ReactPlugin, ViteDevSource, js_bevy::JsPlugin};

fn main() {
    App::new()
        .add_plugins(DefaultPlugins)
        .add_plugins((JsPlugin, ReactPlugin))
        .add_systems(Startup, setup)
        .run();
}

fn setup(mut commands: Commands) {
    commands.spawn(Camera2d);
    commands.spawn(
        ViteDevSource::default()
            .with_entry_point("src/main.tsx")
            .into_bundle(Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                ..default()
            }),
    );
}
```

## 4. Run both processes

From `game/`, run `pnpm --dir ui dev --strictPort`. In another terminal, run `cargo run` from the same directory. Click **Increment** in the game window.

The host looks for Vite at `http://localhost:5173`. Set `.with_dev_server_url(...)` before `.into_bundle(...)` to change it. The bundle includes `ReactHmrRoot` so edits can reload the UI. Vite needs the default `fetch` and `websocket` features on native targets.

## Next steps

- [Build a release](BUILD.md) that launches without Vite. Use only trusted UI code and dev servers.
- [Share game state](BRIDGE.md) with resource stores, query stores and commands.
- [Style components](STYLE_PROPS.md) and [attach gameplay components](ECS_ESCAPE.md).
- [Inspect errors](TROUBLESHOOTING.md) or [explore the entity tree](DEVTOOLS.md).
- Run `cargo doc -p bevy_react --no-deps --open` from this repository to read the Rust API, feature list and compiled examples.
