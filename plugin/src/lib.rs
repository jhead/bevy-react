//! Render React components as native [Bevy UI](bevy::ui) entities.
//!
//! Write the interface in TypeScript with the matching
//! [`bevy-react` package](https://github.com/jhead/bevy-react/tree/main/packages/bevy-react).
//! The [Boa](https://github.com/boa-dev/boa) JavaScript engine runs React, and Bevy
//! handles layout, drawing and input. Use trusted JavaScript bundles that can run
//! without a DOM.
//!
//! # Mount a UI
//!
//! Register [`js_bevy::JsPlugin`] and [`ReactPlugin`] after Bevy's default plugins.
//! The root [`Node`](bevy::prelude::Node) sets the area available to React. Use
//! [`ViteDevSource::into_bundle`] to reload the UI as you edit it.
//!
//! ```no_run
//! use bevy::prelude::*;
//! use bevy_react::{ReactPlugin, ViteDevSource, js_bevy::JsPlugin};
//!
//! fn main() {
//!     App::new()
//!         .add_plugins(DefaultPlugins)
//!         .add_plugins((JsPlugin, ReactPlugin))
//!         .add_systems(Startup, setup)
//!         .run();
//! }
//!
//! fn setup(mut commands: Commands) {
//!     commands.spawn(Camera2d);
//!     commands.spawn(
//!         ViteDevSource::default()
//!             .with_entry_point("src/main.tsx")
//!             .into_bundle(Node {
//!                 width: Val::Percent(100.0),
//!                 height: Val::Percent(100.0),
//!                 ..default()
//!             }),
//!     );
//! }
//! ```
//!
//! Start Vite on `http://localhost:5173`. The entry module must default-export
//! the result of `createBevyApp`. For example, put this in `src/main.tsx`.
//!
//! ```tsx
//! import { Button, Text, createBevyApp, useResource, callNative } from "bevy-react";
//!
//! function ScoreButton() {
//!   const score = useResource<number>("score", 0);
//!   return (
//!     <Button onClick={() => void callNative("increment")}>
//!       <Text>Score: {score}</Text>
//!     </Button>
//!   );
//! }
//!
//! export default createBevyApp(<ScoreButton />);
//! ```
//!
//! # Share state with the game
//!
//! For the button above, add `.init_resource::<Score>()` and
//! `.add_systems(Startup, register_score)` to the app. The game owns the value.
//! [`ReactBridge`] publishes changes to the named store and runs the command on
//! the Bevy side with access to the world. The UI receives the result asynchronously.
//!
//! ```
//! use bevy::prelude::*;
//! use bevy_react::ReactBridge;
//! use serde::Serialize;
//!
//! #[derive(Resource, Clone, Default, Serialize)]
//! struct Score(u32);
//!
//! fn register_score(bridge: Res<ReactBridge>) {
//!     bridge.register_resource_store::<Score>("score");
//!     bridge.register("increment", |world, _| {
//!         let mut score = world.resource_mut::<Score>();
//!         score.0 = score.0.saturating_add(1);
//!         score.0.into()
//!     });
//! }
//! ```
//!
//! Add `serde` with the `derive` feature to your game's dependencies to derive
//! `Serialize`. For collections of entities, use [`ReactBridge::register_query_store`]
//! and [`ReactBridge::mark_query_dirty`]. For custom Bevy components on UI nodes,
//! see [`BundleRegistry`].
//!
//! # Package a game
//!
//! Build the UI and its dependencies into a single ES module. Pick a loading
//! method based on where that module will live.
//!
//! - **In the executable** — [`EmbeddedBundleSource`] accepts an `include_str!`
//!   value. Convert it to [`ReactScriptSource`] and mount it with [`ReactBundle::new`].
//! - **In Bevy assets** — [`ReactAssetBundle`] loads a `.js` or `.mjs` asset.
//! - **On a native filesystem** — [`ReactScriptSource::from_path`] returns an
//!   I/O result so the game can choose how to handle a missing bundle.
//!
//! Watch [`ReactMountStatus`] on a root to display a game-owned fallback after a
//! failure. Correct the script and insert [`ReactDirtyFlag`] to retry.
//! Observe [`js_bevy::JsRuntimeError`] for diagnostics. Despawn the root
//! entity to release its UI.
//!
//! # Cargo features
//!
//! | Feature | Purpose |
//! | --- | --- |
//! | `fetch` (default) | HTTP module loading and JavaScript `fetch` |
//! | `websocket` (default) | Native WebSocket support for Vite hot reload |
//! | `binary_ops` | Batch host mutations using [`react::proto`] |
//! | `bridge-codegen` | Generate TypeScript bindings from Rust types and command metadata |
//! | `devtools` | Local WebSocket inspector for development |
//! | `egui` | In-game node and entity inspector |
//! | `devtools-full` | Both inspectors |
//! | `error-overlay` | Enable the debug error overlay in release builds |
//!
//! For the experimental `wasm32-unknown-unknown` build, disable default features
//! and enable `fetch`. Test the resulting application in your target browser.
//!
//! # Examples and guides
//!
//! [Runnable demos](https://github.com/jhead/bevy-react/tree/main/examples) ·
//! [Build a bundle](https://github.com/jhead/bevy-react/blob/main/docs/BUILD.md) ·
//! [Style reference](https://github.com/jhead/bevy-react/blob/main/docs/STYLE_PROPS.md) ·
//! [Data bridge](https://github.com/jhead/bevy-react/blob/main/docs/BRIDGE.md)

pub mod js;
pub mod js_bevy;
pub mod react;

pub use react::*;
