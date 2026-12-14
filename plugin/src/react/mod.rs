//! React roots, input, state sharing and rendering.
//!
//! Install [`crate::js_bevy::JsPlugin`] and [`ReactPlugin`] once per app.
//! Each [`ReactRoot`] owns a [`ReactContext`] that maps host node IDs to Bevy
//! entities. [`ReactBridge`] connects the UI to game systems.
//!
//! # Load a prebuilt module from Bevy assets
//!
//! Build the UI first and place the resulting module at `assets/ui/app.js`.
//! Register this system at startup in an app with a UI camera.
//!
//! ```no_run
//! use bevy::prelude::*;
//! use bevy_react::ReactAssetBundle;
//!
//! fn spawn_hud(mut commands: Commands, assets: Res<AssetServer>) {
//!     commands.spawn(ReactAssetBundle::new(
//!         Node {
//!             width: Val::Percent(100.0),
//!             height: Val::Percent(100.0),
//!             ..default()
//!         },
//!         &assets,
//!         "ui/app.js",
//!         "hud",
//!     ));
//! }
//! ```

pub mod plugin;

mod asset_source;
mod bridge;
#[cfg(feature = "bridge-codegen")]
pub mod bridge_codegen;
mod client;
pub mod components_registry;
#[cfg(any(feature = "devtools", feature = "egui"))]
pub mod devtools;
mod embedded;
mod event_queue;
mod hmr;
mod native_functions;
pub mod proto;
mod shim;
mod style;
mod systems;
mod vite;
mod widgets;

#[cfg(test)]
mod message_tests;

pub use asset_source::{ReactAssetBundle, ReactAssetSource, ReactJsModule};
pub use bridge::{
    BridgeCall, BridgeCallResult, BridgeCommandMeta, BridgeCommandSet, ReactBridge,
    flush_react_bridge, process_react_bridge_calls, sync_registered_query_stores,
    sync_registered_resource_stores,
};
#[cfg(feature = "bridge-codegen")]
pub use bridge_codegen::{
    GeneratedBridgeTs, assert_bridge_typescript_fresh, default_hud_generated_dir,
    emit_command_wrappers, emit_object_keys_const, emit_type_decl, sync_bridge_typescript,
    write_bridge_typescript,
};
pub use client::*;
pub use components_registry::{BundleRegistry, ReactEntityMap, apply_react_bundles};
#[cfg(feature = "egui")]
pub use devtools::ReactNodeInspectorPlugin;
#[cfg(all(feature = "devtools", not(target_arch = "wasm32")))]
pub use devtools::{DEVTOOLS_WS_ADDR, DEVTOOLS_WS_PORT, ReactDevToolsBridge, ReactDevToolsPlugin};
pub use embedded::EmbeddedBundleSource;
pub use event_queue::{FLUSH_EVENTS_SCRIPT, ReactEvent, ReactEventQueue};
pub use hmr::{ReactHmrRoot, ReactReloadFlag};
pub use native_functions::ReactJsExtension;
pub use plugin::{ReactDefaultFontPlugin, ReactPlugin};
pub use systems::*;
pub use vite::*;
