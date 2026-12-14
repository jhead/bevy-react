//! React root teardown when a [`ReactRoot`] component is removed or its entity despawned.

use bevy::prelude::*;

use crate::js_bevy::JsClientResource;
use crate::react::ReactEntityMap;
use crate::react::systems::types::*;

/// Observer: clean Bevy + JS state when a `ReactRoot` is removed (including despawn).
///
/// Runs while component data is still readable (`Remove` fires before the remove).
pub fn on_react_root_removed(
    remove: On<Remove, ReactRoot>,
    mut roots: Query<(&ReactRoot, Option<&mut ReactContext>)>,
    entity_map: Option<Res<ReactEntityMap>>,
    mut root_map: ResMut<ReactRootMap>,
    mut focused: ResMut<FocusedNode>,
    mut commands: Commands,
    js_client: Option<Res<JsClientResource>>,
) {
    let entity = remove.entity;
    let Ok((root, context)) = roots.get_mut(entity) else {
        return;
    };

    let root_id = root.id.clone();
    let owned = root_map.roots.get(&root_id).is_some_and(|e| *e == entity);
    if owned {
        root_map.roots.remove(&root_id);
    }

    let node_entities: Vec<Entity> = context
        .as_ref()
        .map(|ctx| ctx.nodes.values().copied().collect())
        .unwrap_or_default();

    if let Some(map) = entity_map {
        map.remove_entities(&node_entities);
    }

    if focused
        .entity
        .is_some_and(|e| e == entity || node_entities.contains(&e))
    {
        *focused = FocusedNode::default();
    }

    // Despawn mapped host nodes (including orphans detached from the hierarchy).
    // Skip the root entity itself — it is already being removed/despawned.
    for node_entity in node_entities {
        if node_entity == entity {
            continue;
        }
        if let Ok(mut entity_commands) = commands.get_entity(node_entity) {
            entity_commands.try_despawn();
        }
    }

    if let Some(mut context) = context {
        context.nodes.clear();
        context.root = None;
    }

    if owned && let Some(js_client) = js_client {
        js_client.execute(format!(
            "globalThis.__react_unmount_root?.({});",
            serde_json::json!(root_id),
        ));
    }
}
