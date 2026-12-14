//! JavaScript Bevy Plugin Implementation

use bevy::prelude::*;
use std::{ops::Deref, sync::Arc};

#[cfg(all(feature = "websocket", not(target_arch = "wasm32")))]
use crate::js::WebSocketExtension;
use crate::js::{JsEngineBuilder, JsEngineClient, JsEngineExtension, JsErrorRecord, JsErrorSource};

/// Orders script loading after extension registration has been enqueued.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct JsExtensionsReady;

/// Runs after the JS error reporter is synced into [`JsRuntimeError`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct JsRuntimeErrorSyncSet;

/// Bevy Resource wrapper for JsEngineClient.
///
/// This allows the JsEngineClient to be used as a Bevy Resource while
/// keeping the js module free of Bevy dependencies.
#[derive(Resource, Clone)]
pub struct JsClientResource(JsEngineClient);

impl Deref for JsClientResource {
    type Target = JsEngineClient;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

// Headless hosts and tests can drop the Bevy World without sending AppExit.
// Keep this guard separate from the cloneable public resource.
#[derive(Resource)]
struct ShutdownOnDrop(JsEngineClient);

impl Drop for ShutdownOnDrop {
    fn drop(&mut self) {
        self.0.shutdown();
    }
}

/// Visible Bevy-side error state for JS script/module/console/uncaught failures,
/// React reports, and native engine panic restarts.
///
/// Updated each frame from the shared [`crate::js::JsErrorReporter`].
/// In debug builds or with `error-overlay`, [`JsPlugin`] shows a built-in high-z-index overlay for `last_error`
/// (dismiss with the button or Escape). Watch `engine_generation` to detect
/// native JS-thread restarts (re-dirty React roots as needed).
#[derive(Resource, Debug, Clone, Default)]
pub struct JsRuntimeError {
    pub last_error: Option<JsErrorRecord>,
    pub engine_generation: u64,
}

impl JsRuntimeError {
    pub fn clear(&mut self) {
        self.last_error = None;
    }

    pub fn source(&self) -> Option<JsErrorSource> {
        self.last_error.as_ref().map(|e| e.source)
    }
}

/// Bevy plugin for JavaScript engine integration.
///
/// This plugin:
/// - Starts the JS engine on a dedicated thread
/// - Exposes `JsClientResource` as a Bevy resource for script execution
/// - Ticks the JS event loop each frame
/// - Syncs [`JsRuntimeError`] from the JS error reporter
/// - Shows the latest JS / React failure in debug builds or with the `error-overlay` feature
/// - Shuts down the engine on [`AppExit`]
///
/// ## Usage
///
/// ```no_run
/// use bevy::prelude::*;
/// use bevy_react::js_bevy::JsPlugin;
/// App::new()
///     .add_plugins(DefaultPlugins)
///     .add_plugins(JsPlugin)
///     .run();
/// ```
pub struct JsPlugin;

impl Plugin for JsPlugin {
    fn build(&self, app: &mut App) {
        log::info!("Starting JS engine...");

        let builder = JsEngineBuilder::new();

        #[cfg(all(feature = "websocket", not(target_arch = "wasm32")))]
        let builder = builder.with_extension(WebSocketExtension {});

        let engine = builder.build().unwrap();

        let client = engine.start().unwrap();

        app.insert_resource(ShutdownOnDrop(client.clone()))
            .insert_resource(JsClientResource(client))
            .init_resource::<JsRuntimeError>()
            .add_systems(
                Update,
                (tick_js_engine, sync_js_runtime_error)
                    .chain()
                    .in_set(JsRuntimeErrorSyncSet),
            )
            .add_systems(Update, on_extension_added.in_set(JsExtensionsReady))
            .add_systems(Last, shutdown_js_engine_on_exit);

        #[cfg(any(debug_assertions, feature = "error-overlay"))]
        super::error_overlay::register(app);
    }
}

/// Tick the JS event loop each frame.
fn tick_js_engine(client: Res<JsClientResource>) {
    client.flush_event_loop();
}

/// Pull the latest JS error (and engine generation) into a Bevy resource.
fn sync_js_runtime_error(client: Res<JsClientResource>, mut runtime_error: ResMut<JsRuntimeError>) {
    runtime_error.engine_generation = client.error_reporter().generation();
    if let Some(record) = client.error_reporter().take() {
        runtime_error.last_error = Some(record);
    }
}

fn shutdown_js_engine_on_exit(mut exits: MessageReader<AppExit>, client: Res<JsClientResource>) {
    if exits.is_empty() {
        return;
    }
    // Consume so we only shut down once even if multiple exit messages arrive.
    for _ in exits.read() {}
    log::info!("AppExit received — shutting down JS engine");
    client.shutdown();
}

#[derive(Component)]
pub struct JsEngineExtensionComponent(pub Arc<Box<dyn JsEngineExtension>>);

impl JsEngineExtensionComponent {
    pub fn new<T: JsEngineExtension>(extension: T) -> Self {
        JsEngineExtensionComponent(Arc::new(Box::new(extension)))
    }
}

#[derive(Component)]
struct JsEngineExtensionRegistered;

fn on_extension_added(
    mut commands: Commands,
    client: Res<JsClientResource>,
    extensions: Query<(&JsEngineExtensionComponent, Entity), Without<JsEngineExtensionRegistered>>,
) {
    for (extension, entity) in extensions.iter() {
        client.0.register_extension(extension.0.clone());
        commands.entity(entity).insert(JsEngineExtensionRegistered);
    }
}
