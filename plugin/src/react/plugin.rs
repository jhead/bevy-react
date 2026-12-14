//! React Plugin for Bevy
//!
//! Provides infrastructure for React UI rendering using the js_bevy plugin.

use bevy::prelude::*;

use crate::js_bevy::{
    JsClientResource, JsEngineExtensionComponent, JsExtensionsReady, JsRuntimeError,
    JsRuntimeErrorSyncSet,
};
use crate::react::ReactClient;
use crate::react::asset_source::{
    ReactJsModule, ReactJsModuleLoader, reload_modified_react_assets, resolve_react_assets,
};
use crate::react::bridge::{ReactBridge, flush_react_bridge, process_react_bridge_calls};
use crate::react::components_registry::{BundleRegistry, ReactEntityMap, apply_react_bundles};
use crate::react::event_queue::ReactEventQueue;
use crate::react::hmr::{ReactReloadFlag, apply_react_hmr_reloads};
use crate::react::native_functions::ReactJsExtension;
use crate::react::systems::*;
use crate::react::widgets::add_widget_plugins;

/// Loads an asset path into [`ReactDefaultFont`] at startup.
///
/// ```no_run
/// use bevy::prelude::*;
/// use bevy_react::{ReactPlugin, ReactDefaultFontPlugin, js_bevy::JsPlugin};
///
/// App::new()
///     .add_plugins(DefaultPlugins)
///     .add_plugins((JsPlugin, ReactPlugin))
///     .add_plugins(ReactDefaultFontPlugin::new("fonts/FiraSans.ttf"));
/// ```
pub struct ReactDefaultFontPlugin {
    path: String,
}

impl ReactDefaultFontPlugin {
    pub fn new(path: impl Into<String>) -> Self {
        Self { path: path.into() }
    }
}

impl Plugin for ReactDefaultFontPlugin {
    fn build(&self, app: &mut App) {
        let path = self.path.clone();
        app.init_resource::<ReactDefaultFont>().add_systems(
            Startup,
            move |mut fonts: ResMut<ReactDefaultFont>, asset_server: Res<AssetServer>| {
                fonts.0 = Some(asset_server.load(path.clone()));
            },
        );
    }
}

/// Mounts React roots, applies UI mutations and dispatches input and state.
///
/// Add this plugin after Bevy's default plugins and [`crate::js_bevy::JsPlugin`].
/// Use [`crate::ViteDevSource::into_bundle`] for hot reload, [`ReactBundle::new`]
/// for a ready script or [`crate::ReactAssetBundle`] for a Bevy asset.
///
/// The plugin provides [`ReactBridge`] as a resource. Register your stores and
/// commands in startup systems. See the [crate example](crate) for a complete setup.
pub struct ReactPlugin;

impl Plugin for ReactPlugin {
    fn build(&self, app: &mut App) {
        log::info!("Building React plugin...");

        add_widget_plugins(app);

        app.init_asset::<ReactJsModule>()
            .init_asset_loader::<ReactJsModuleLoader>()
            .init_resource::<ReactRootMap>()
            .init_resource::<FocusedNode>()
            .init_resource::<ReactEventQueue>()
            .init_resource::<ReactBridge>()
            .init_resource::<ReactReloadFlag>()
            .init_resource::<ReactDefaultFont>()
            .init_resource::<BundleRegistry>()
            .init_resource::<ReactEntityMap>()
            .add_message::<RequestReactFocus>()
            .add_message::<RequestReactBlur>()
            .add_observer(on_react_root_removed)
            .add_systems(Startup, register_react_extension)
            .add_systems(
                Update,
                (
                    remount_after_restart,
                    resolve_react_assets,
                    reload_modified_react_assets,
                    apply_react_hmr_reloads,
                    execute_react_scripts,
                    sync_mount_results,
                )
                    .chain()
                    .after(JsExtensionsReady)
                    .after(JsRuntimeErrorSyncSet)
                    .before(process_react_messages),
            )
            .add_systems(
                Update,
                (
                    process_react_messages,
                    ApplyDeferred,
                    apply_react_bundles,
                    process_react_bridge_calls,
                    handle_input_interactions,
                    handle_pointer_move,
                    handle_click_outside_blur,
                    handle_wheel_scroll,
                    apply_focus_requests,
                    apply_interaction_styles,
                    handle_keyboard_input,
                    flush_react_events,
                    publish_viewport,
                    flush_react_bridge,
                    #[cfg(debug_assertions)]
                    inspect,
                )
                    .chain(),
            );

        #[cfg(all(feature = "devtools", not(target_arch = "wasm32")))]
        {
            app.add_plugins(crate::react::devtools::ReactDevToolsPlugin);
        }

        #[cfg(feature = "egui")]
        {
            app.add_plugins(crate::react::devtools::ReactNodeInspectorPlugin);
        }

        log::info!("React plugin configured");
    }
}

/// Logical pixels match the values used by Bevy's UI layout.
fn publish_viewport(
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    mut previous: Local<Option<(f32, f32, f32)>>,
    bridge: Res<ReactBridge>,
) {
    let current = windows
        .single()
        .ok()
        .map(|w| (w.width(), w.height(), w.scale_factor()));
    if *previous != current {
        *previous = current;
        bridge.publish("bevy-react:viewport", current.map(|(width, height, scale)| {
            serde_json::json!({ "width": width, "height": height, "scaleFactor": scale })
        }));
    }
}

/// System to register the React extension with the JS engine
fn register_react_extension(
    mut commands: Commands,
    event_queue: Res<ReactEventQueue>,
    bridge: Res<ReactBridge>,
    reload_flag: Res<ReactReloadFlag>,
    entity_map: Res<ReactEntityMap>,
    #[cfg(all(feature = "devtools", not(target_arch = "wasm32")))] inspector: Option<
        Res<crate::react::ReactDevToolsBridge>,
    >,
) {
    let (client, receiver) = ReactClient::new();

    let react_ext = ReactJsExtension::new(
        client,
        event_queue.clone(),
        bridge.clone(),
        reload_flag.clone(),
        entity_map.clone(),
    );
    #[cfg(all(feature = "devtools", not(target_arch = "wasm32")))]
    let react_ext = {
        let mut extension = react_ext;
        extension.devtools = inspector.is_some();
        extension
    };
    commands.spawn(JsEngineExtensionComponent::new(react_ext));
    commands.insert_resource(ReactMessageReceiver(receiver));
}

/// A fresh Boa context has no fiber roots. Discard work bound to the previous
/// context, including detached nodes that would survive a container clear.
fn remount_after_restart(world: &mut World, mut generation: Local<u64>) {
    let Some(runtime) = world.get_resource::<JsRuntimeError>() else {
        return;
    };
    if runtime.engine_generation == *generation {
        return;
    }
    *generation = runtime.engine_generation;
    world.resource::<ReactBridge>().reset_context();
    world.resource::<ReactEventQueue>().reset_context();
    world.resource::<ReactMessageReceiver>().0.drain();
    *world.resource_mut::<FocusedNode>() = FocusedNode::default();

    let mut old_nodes = Vec::new();
    let mut roots = Vec::new();
    let mut query = world
        .query_filtered::<(Entity, &mut ReactContext), (With<ReactRoot>, With<ReactScriptSource>)>(
        );
    for (entity, mut context) in query.iter_mut(world) {
        old_nodes.extend(context.nodes.drain().map(|(_, entity)| entity));
        roots.push(entity);
    }
    world
        .resource::<ReactEntityMap>()
        .remove_entities(&old_nodes);
    for entity in old_nodes {
        if let Ok(entity) = world.get_entity_mut(entity) {
            entity.despawn();
        }
    }
    for entity in roots {
        world.entity_mut(entity).insert(ReactDirtyFlag);
    }
}

#[derive(Component)]
struct MountAttempt(u64);

fn sync_mount_results(
    queue: Res<ReactEventQueue>,
    roots: Res<ReactRootMap>,
    mut statuses: Query<(&MountAttempt, &mut ReactMountStatus)>,
) {
    for (id, attempt, error) in queue.take_mount_results() {
        if let Some(entity) = roots.roots.get(&id)
            && let Ok((current, mut status)) = statuses.get_mut(*entity)
            && attempt == current.0
        {
            *status = error.map_or(ReactMountStatus::Mounted, ReactMountStatus::Failed);
        }
    }
}

fn execute_react_scripts(
    mut next_attempt: Local<u64>,
    mut commands: Commands,
    mut scripts: Query<
        (Entity, &ReactRoot, &ReactScriptSource, Mut<ReactContext>),
        With<ReactDirtyFlag>,
    >,
    js_client: Option<Res<JsClientResource>>,
    mut root_map: ResMut<ReactRootMap>,
) {
    let Some(js_client) = js_client else {
        return;
    };

    for (entity, root, script, mut context) in scripts.iter_mut() {
        if root_map
            .roots
            .get(&root.id)
            .is_some_and(|owner| *owner != entity)
        {
            log::error!("Duplicate React root ID '{}'", root.id);
            commands
                .entity(entity)
                .remove::<ReactDirtyFlag>()
                .insert(ReactMountStatus::Failed("Duplicate root ID".into()));
            continue;
        }
        *next_attempt += 1;
        commands
            .entity(entity)
            .insert((MountAttempt(*next_attempt), ReactMountStatus::Loading));
        js_client.load_esm_module(&script.module_name, &script.source_string);
        // JSON literals preserve quotes, paths and Unicode in user-provided IDs.
        // A fresh script owns each import. Boa requires a stable module for
        // each (referrer, specifier) pair, even after a bundle is reloaded.
        js_client.execute(format!(
            "__react_mount_root({}, import({}), {});",
            serde_json::json!(root.id),
            serde_json::json!(script.module_name),
            *next_attempt,
        ));

        context.root = Some(entity);
        root_map.roots.insert(root.id.clone(), entity);
        commands.entity(entity).remove::<ReactDirtyFlag>();
    }
}

#[cfg(all(
    test,
    not(any(target_arch = "wasm32", feature = "egui", feature = "devtools"))
))]
mod tests {
    use super::*;
    use crate::js_bevy::JsPlugin;
    use bevy::picking::hover::HoverMap;
    use std::time::{Duration, Instant};

    #[test]
    fn viewport_tracks_logical_window_size_until_removed() {
        let mut app = App::new();
        app.init_resource::<ReactBridge>()
            .add_systems(Update, publish_viewport);
        let bridge = app.world().resource::<ReactBridge>().clone();
        let channel = "bevy-react:viewport";
        let entity = app
            .world_mut()
            .spawn((
                Window {
                    resolution: bevy::window::WindowResolution::new(1280, 720)
                        .with_scale_factor_override(2.0),
                    ..default()
                },
                bevy::window::PrimaryWindow,
            ))
            .id();
        app.update();
        assert_eq!(
            bridge.get_state(channel),
            Some(serde_json::json!({"width": 640.0, "height": 360.0, "scaleFactor": 2.0}))
        );
        bridge.drain_state_updates();
        app.update();
        assert!(!bridge.has_pending_state());
        app.world_mut()
            .get_mut::<Window>(entity)
            .unwrap()
            .resolution
            .set(800., 600.);
        app.update();
        assert_eq!(bridge.get_state(channel).unwrap()["width"], 800.);
        app.world_mut().despawn(entity);
        app.update();
        assert_eq!(bridge.get_state(channel), Some(serde_json::Value::Null));
    }

    fn tick_until(app: &mut App, predicate: impl Fn(&World) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            app.update();
            if predicate(app.world()) {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "JS did not respond: {:?}",
                app.world().resource::<JsRuntimeError>().last_error
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn invalid_replacement_fails_instead_of_reusing_cached_module_and_can_retry() {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin::default(),
            bevy::input::InputPlugin,
        ))
        .init_resource::<HoverMap>()
        .add_plugins((JsPlugin, ReactPlugin));
        let source = |text: &str| ReactScriptSource::from_string("replace-me", text);
        let valid = "export default { render() {} }";
        let root = app
            .world_mut()
            .spawn(ReactBundle::new(Node::default(), source(valid)))
            .id();
        let mounted =
            |world: &World| world.get::<ReactMountStatus>(root) == Some(&ReactMountStatus::Mounted);
        tick_until(&mut app, mounted);
        for bad in [
            "export default {",
            "export default {}",
            "export default {render(){throw Error('oops')}}",
        ] {
            app.world_mut()
                .entity_mut(root)
                .insert((source(bad), ReactDirtyFlag));
            tick_until(&mut app, |world| {
                matches!(
                    world.get::<ReactMountStatus>(root),
                    Some(ReactMountStatus::Failed(_))
                )
            });
            app.world_mut()
                .entity_mut(root)
                .insert((source(valid), ReactDirtyFlag));
            tick_until(&mut app, mounted);
        }
        app.world().resource::<JsClientResource>().shutdown();
    }

    #[test]
    fn first_frame_mount_restart_and_teardown_use_the_active_module() {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin::default(),
            bevy::input::InputPlugin,
        ))
        .init_resource::<HoverMap>()
        .add_plugins((
            bevy::ui_widgets::UiWidgetsPlugins,
            bevy::input_focus::InputDispatchPlugin,
        ))
        .add_plugins((JsPlugin, ReactPlugin));
        // The name deliberately includes both quote styles and a backslash.
        let source = ReactScriptSource::from_string(
            "app's \"module\"\\name",
            r#"
            export default {
                render(id) {
                    const node = __react_create_node(id, 'bevy-node', '{}');
                    __react_append_child(id, 0, node);
                },
                unmount(id) { __react_call("unmounted", JSON.stringify(id)); }
            }
        "#,
        );
        let root = app
            .world_mut()
            .spawn(ReactBundle::new(Node::default(), source))
            .id();
        let root_id = app.world().get::<ReactRoot>(root).unwrap().id.clone();
        let (sender, receiver) = std::sync::mpsc::channel();
        app.world()
            .resource::<ReactBridge>()
            .register("unmounted", move |_, arg| {
                sender.send(arg).unwrap();
                serde_json::Value::Null
            });

        tick_until(&mut app, |world| {
            !world.get::<ReactContext>(root).unwrap().nodes.is_empty()
        });
        let context = app.world().get::<ReactContext>(root).unwrap();
        let (&node_id, &entity) = context.nodes.iter().next().unwrap();
        let js = app.world().resource::<JsClientResource>().clone();
        // Simulate the notification sent when the engine rebuilds its context.
        js.error_reporter().bump_generation();
        tick_until(&mut app, |world| {
            let ctx = world.get::<ReactContext>(root).unwrap();
            ctx.nodes.len() == 1 && !ctx.nodes.contains_key(&node_id)
        });
        assert!(
            app.world()
                .resource::<ReactEntityMap>()
                .get(node_id)
                .is_none()
        );
        assert!(app.world().get_entity(entity).is_err());
        // The simulated restart preserved the JS realm, so replacing the
        // first module must have unmounted the old app once.
        tick_until(&mut app, |_| receiver.try_recv().is_ok());
        js.clear_esm_module_cache();
        app.world_mut().despawn(root);
        tick_until(&mut app, |_| {
            receiver.try_recv().is_ok_and(|id| id == root_id)
        });
        assert!(
            app.world()
                .resource::<JsRuntimeError>()
                .last_error
                .is_none()
        );
        js.shutdown();
    }
}
