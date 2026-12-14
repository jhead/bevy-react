# Package the UI with your game

The host runs a single JavaScript ES module inside Boa. Bundle React, the renderer and your UI together. Fonts and images referenced by Bevy asset paths still belong in your game's assets.

## Run the release demo

From the repository root, build the renderer and the demo UI before compiling the game.

```sh
pnpm install --frozen-lockfile --ignore-scripts
pnpm --filter bevy-react build
pnpm --dir examples/demo/ui build
cargo run --release -p demo
```

The example embeds `examples/demo/ui/dist/app.js` at compile time. After changing UI code, rebuild that file and rerun Cargo. You can stop Vite before launching the release binary.

## Configure your own UI

Use the [demo configuration](../examples/demo/ui/vite.config.ts) as a starting point. Keep `src/main.tsx` as the entry and default-export `createBevyApp(<App />)`. The following configuration also inlines dynamic imports for projects that would otherwise produce split chunks.

```ts
// ui/vite.config.ts
import react from "@vitejs/plugin-react";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vite";

export default defineConfig(({ mode }) => ({
  plugins: [react()],
  optimizeDeps: { entries: ["src/main.tsx"] },
  resolve: { dedupe: ["react"] },
  define: {
    "process.env.NODE_ENV": JSON.stringify(mode === "production" ? "production" : "development"),
  },
  build: {
    lib: {
      entry: fileURLToPath(new URL("./src/main.tsx", import.meta.url)),
      formats: ["es"],
      fileName: () => "app.js",
    },
    rollupOptions: { output: { inlineDynamicImports: true } },
    target: "esnext",
    sourcemap: true,
  },
}));
```

Run `pnpm --dir ui build` from the game directory. Expect one executable module at `ui/dist/app.js` and an optional source map. Avoid imports that require a DOM, external npm modules or CSS files at runtime.

## Choose a loading method

These snippets assume `JsPlugin`, `ReactPlugin` and a camera as in [Getting started](GETTING_STARTED.md).

### Embed the bundle

This example assumes `src/main.rs` and `ui/dist/app.js` under the game directory. The conditional compilation keeps debug builds independent of the generated file.

```rust
use bevy::prelude::*;
use bevy_react::{EmbeddedBundleSource, ReactBundle, ViteDevSource};

fn mount_ui(mut commands: Commands) {
    let root = Node {
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        ..default()
    };

    #[cfg(debug_assertions)]
    commands.spawn(ViteDevSource::default().with_entry_point("src/main.tsx").into_bundle(root));

    #[cfg(not(debug_assertions))]
    {
        let app = EmbeddedBundleSource::new("game-ui", include_str!("../ui/dist/app.js"));
        commands.spawn(ReactBundle::new(root, app.into()));
    }
}
```

`ReactScriptSource::auto` and `auto_with` also choose a source based on `debug_assertions`. The latter defers constructing the selected value. Rust expands `include_str!` at compile time even inside a closure, so use `#[cfg]` when the release file may be missing during development.

### Load a Bevy asset

Copy `app.js` to `assets/ui/app.js` and ship the assets with the game. Give each independently loaded module a distinct name.

```rust
use bevy::prelude::*;
use bevy_react::ReactAssetBundle;

fn mount_ui(mut commands: Commands, assets: Res<AssetServer>) {
    commands.spawn(ReactAssetBundle::new(
        Node::default(),
        &assets,
        "ui/app.js",
        "game-ui",
    ));
}
```

### Read from disk on native targets

`ReactScriptSource::from_path(path)` returns an I/O result. Resolve the path relative to a known installation directory and handle a missing file before spawning the root. A compile-time source directory such as `CARGO_MANIFEST_DIR` may be absent on the player's machine.

## Before distribution

- Test the packaged executable from a different directory with Vite stopped. Exercise menus, input and a state update from Rust.
- Keep `devtools`, `egui` and `error-overlay` disabled for players. A self-contained bundle can use `default-features = false` on `bevy_react` if it needs neither network feature.
- Decide what players see if loading fails. Read `js_bevy::JsRuntimeError` from Rust, where you can still offer a fallback if React fails.
- Use [the manual checklist](DEMO_SMOKE.md) and profile a release build on your target hardware.
