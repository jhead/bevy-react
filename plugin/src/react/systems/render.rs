use bevy::prelude::*;

use crate::react::client::ReactClientProto;
use crate::react::components_registry::{self, ReactEntityMap};
use crate::react::style::{NodeProps, parse_props};
use crate::react::systems::interaction_style::{
    apply_style, refresh_inheritance, sync_react_style_state,
};
use crate::react::systems::types::*;
use crate::react::widgets::{
    insert_button_widget, insert_checkbox_widget, insert_slider_thumb, insert_slider_widget,
    sync_widget_props,
};

/// Process incoming React messages and apply them to the ECS
pub fn process_react_messages(
    mut commands: Commands,
    receiver: Option<Res<ReactMessageReceiver>>,
    root_map: Res<ReactRootMap>,
    entity_map: Res<ReactEntityMap>,
    default_font: Option<Res<ReactDefaultFont>>,
    root_fonts: Query<&ReactRootFont>,
    mut contexts: Query<(Entity, Mut<ReactContext>)>,
) {
    let Some(receiver) = receiver else {
        return;
    };

    let plugin_default = default_font.and_then(|f| f.0.clone());

    // Process all pending messages
    for message in receiver.0.drain() {
        log::trace!("Processing React message: {:?}", message);
        match message {
            ReactClientProto::CreateNode {
                root_id,
                node_id,
                node_type,
                props_json,
            } => {
                let Some(root) = root_map.roots.get(&root_id) else {
                    continue;
                };
                let Ok((_, mut context)) = contexts.get_mut(*root) else {
                    continue;
                };
                let fallback_font = resolve_fallback_font(*root, &root_fonts, &plugin_default);

                handle_create_node(
                    &mut commands,
                    context.as_mut(),
                    fallback_font.as_ref(),
                    &entity_map,
                    node_id,
                    &node_type,
                    &props_json,
                );
            }

            ReactClientProto::CreateText {
                root_id,
                node_id,
                content,
            } => {
                let Some(root) = root_map.roots.get(&root_id) else {
                    continue;
                };
                let Ok((_, mut context)) = contexts.get_mut(*root) else {
                    continue;
                };
                let fallback_font = resolve_fallback_font(*root, &root_fonts, &plugin_default);

                handle_create_text(
                    &mut commands,
                    context.as_mut(),
                    fallback_font.as_ref(),
                    &entity_map,
                    node_id,
                    &content,
                );
            }

            ReactClientProto::AppendChild {
                root_id,
                parent_id,
                child_id,
            } => {
                log::debug!(
                    "Appending child: root_id={}, parent_id={}, child_id={}",
                    root_id,
                    parent_id,
                    child_id
                );
                let Some(root) = root_map.roots.get(&root_id) else {
                    continue;
                };
                let Ok((_, mut context)) = contexts.get_mut(*root) else {
                    continue;
                };

                handle_append_child(&mut commands, context.as_mut(), parent_id, child_id);
            }

            ReactClientProto::RemoveChild {
                root_id,
                parent_id,
                child_id,
            } => {
                let Some(root) = root_map.roots.get(&root_id) else {
                    continue;
                };
                let Ok((_, mut context)) = contexts.get_mut(*root) else {
                    continue;
                };

                handle_remove_child(&mut commands, context.as_mut(), parent_id, child_id);
            }

            ReactClientProto::UpdateNode {
                root_id,
                node_id,
                props_json,
            } => {
                let Some(root) = root_map.roots.get(&root_id) else {
                    continue;
                };
                let Ok((_, mut context)) = contexts.get_mut(*root) else {
                    continue;
                };

                let fallback_font = resolve_fallback_font(*root, &root_fonts, &plugin_default);

                handle_update_node(
                    &mut commands,
                    context.as_mut(),
                    fallback_font.as_ref(),
                    &entity_map,
                    node_id,
                    &props_json,
                );
            }

            ReactClientProto::UpdateText {
                root_id,
                node_id,
                content,
            } => {
                let Some(root) = root_map.roots.get(&root_id) else {
                    continue;
                };
                let Ok((_, mut context)) = contexts.get_mut(*root) else {
                    continue;
                };

                handle_update_text(&mut commands, context.as_mut(), node_id, &content);
            }

            ReactClientProto::InsertBefore {
                root_id,
                parent_id,
                child_id,
                before_id,
            } => {
                let Some(root) = root_map.roots.get(&root_id) else {
                    continue;
                };
                let Ok((_, mut context)) = contexts.get_mut(*root) else {
                    continue;
                };

                handle_insert_before(
                    &mut commands,
                    context.as_mut(),
                    parent_id,
                    child_id,
                    before_id,
                );
            }

            ReactClientProto::DestroyNode { root_id, node_id } => {
                let Some(root) = root_map.roots.get(&root_id) else {
                    continue;
                };
                let Ok((context_entity, mut context)) = contexts.get_mut(*root) else {
                    continue;
                };

                handle_destroy_node(
                    &mut commands,
                    context_entity,
                    context.as_mut(),
                    &entity_map,
                    node_id,
                );
            }

            ReactClientProto::ClearContainer { root_id } => {
                let Some(root) = root_map.roots.get(&root_id) else {
                    log::error!("Failed to get root for clear container: {}", root_id);
                    continue;
                };
                let Ok((_, mut context)) = contexts.get_mut(*root) else {
                    log::error!("Failed to get context for root: {}", root_id);
                    continue;
                };

                log::debug!("Clearing container: {}", root_id);
                handle_clear_container(&mut commands, *root, &mut context, &entity_map);
            }

            ReactClientProto::Complete => {
                log::trace!("React batch complete");
            }
        }
    }
}

fn resolve_fallback_font(
    root: Entity,
    root_fonts: &Query<&ReactRootFont>,
    plugin_default: &Option<Handle<Font>>,
) -> Option<Handle<Font>> {
    root_fonts
        .get(root)
        .ok()
        .map(|f| f.0.clone())
        .or_else(|| plugin_default.clone())
}

/// Create a new UI node
fn handle_create_node(
    commands: &mut Commands,
    context: &mut ReactContext,
    fallback_font: Option<&Handle<Font>>,
    entity_map: &ReactEntityMap,
    node_id: u64,
    node_type: &str,
    props_json: &str,
) {
    let props = parse_props(props_json);
    let style = Node::default();

    let mut entity_commands = match node_type {
        "bevy-button" => {
            // Legacy UI Button (Interaction) + headless ui_widgets::Button (Pressed/a11y).
            let mut cmd = commands.spawn((Button, style, ReactNode { node_id }));
            insert_button_widget(&mut cmd);
            cmd
        }

        "bevy-slider" => {
            let mut cmd = commands.spawn((style, ReactNode { node_id }));
            insert_slider_widget(&mut cmd, props_json);
            cmd
        }

        "bevy-slider-thumb" => {
            let mut cmd = commands.spawn((style, ReactNode { node_id }));
            insert_slider_thumb(&mut cmd);
            cmd
        }

        "bevy-checkbox" => {
            let mut cmd = commands.spawn((style, ReactNode { node_id }));
            insert_checkbox_widget(&mut cmd, props_json);
            cmd
        }

        "bevy-image" => commands.spawn((style, ReactNode { node_id })),
        "bevy-text" => commands.spawn((Text::default(), ReactNode { node_id }, ReactTextNode)),

        "bevy-node" => {
            // Regular node
            commands.spawn((style, ReactNode { node_id }))
        }

        "bevy-text-input" => {
            // Text input container node - marked as focusable for keyboard events
            commands.spawn((style, ReactNode { node_id }, Focusable))
        }

        _ => {
            log::warn!("Unknown node type: {}", node_type);
            return;
        }
    };

    // Apply interaction component if needed
    entity_commands.insert(Interaction::default());

    let entity = entity_commands.id();
    queue_props(commands, entity, props, fallback_font);
    context.nodes.insert(node_id, entity);
    components_registry::sync_bundle_names(commands, entity_map, entity, node_id, props_json);

    log::debug!(
        "Created {} node: id={} entity={:?}",
        node_type,
        node_id,
        entity
    );
}

/// Create a text node
fn handle_create_text(
    commands: &mut Commands,
    context: &mut ReactContext,
    fallback_font: Option<&Handle<Font>>,
    entity_map: &ReactEntityMap,
    node_id: u64,
    content: &str,
) {
    let cmd = commands.spawn((
        Text::new(content.to_string()),
        ReactNode { node_id },
        ReactTextNode,
    ));
    let entity = cmd.id();
    queue_props(commands, entity, NodeProps::default(), fallback_font);

    context.nodes.insert(node_id, entity);
    components_registry::sync_bundle_names(commands, entity_map, entity, node_id, "{}");
    log::debug!(
        "Created text node: id={} entity={:?} text={}",
        node_id,
        entity,
        content
    );
}

/// Append a child to a parent
fn handle_append_child(
    commands: &mut Commands,
    context: &ReactContext,
    parent_id: u64,
    child_id: u64,
) {
    // Special case: parent_id 0 means root container
    let parent_entity = if parent_id == 0 {
        context.root
    } else {
        context.nodes.get(&parent_id).copied()
    };

    let child_entity = context.nodes.get(&child_id).copied();

    match (parent_entity, child_entity) {
        (Some(parent), Some(child)) => {
            commands.entity(parent).add_child(child);
            commands.queue(move |world: &mut World| refresh_inheritance(world, child));
            log::debug!(
                "Appended child: parent={:?} child={:?}",
                parent_id,
                child_id
            );
        }
        _ => {
            log::warn!(
                "Failed to append child: parent_id={} child_id={} (entities not found)",
                parent_id,
                child_id
            );
        }
    }
}

/// Remove a child from a parent
fn handle_remove_child(
    commands: &mut Commands,
    context: &ReactContext,
    parent_id: u64,
    child_id: u64,
) {
    let child_entity = context.nodes.get(&child_id).copied();

    if let Some(child) = child_entity {
        commands.entity(child).remove_parent_in_place();
        commands.queue(move |world: &mut World| refresh_inheritance(world, child));
        log::debug!("Removed child: parent={} child={:?}", parent_id, child_id);
    } else {
        log::warn!(
            "Failed to remove child: child_id={} (entity not found)",
            child_id
        );
    }
}

/// Update node properties
fn handle_update_node(
    commands: &mut Commands,
    context: &ReactContext,
    fallback_font: Option<&Handle<Font>>,
    entity_map: &ReactEntityMap,
    node_id: u64,
    props_json: &str,
) {
    let Some(entity) = context.nodes.get(&node_id).copied() else {
        log::warn!("Failed to update node: id={} (entity not found)", node_id);
        return;
    };

    queue_props(commands, entity, parse_props(props_json), fallback_font);
    sync_widget_props(commands, entity, props_json.to_string());
    components_registry::sync_bundle_names(commands, entity_map, entity, node_id, props_json);
    log::debug!("Updated node: id={}", node_id);
}

/// Update text content
fn handle_update_text(
    commands: &mut Commands,
    context: &ReactContext,
    node_id: u64,
    content: &str,
) {
    let Some(entity) = context.nodes.get(&node_id).copied() else {
        log::warn!("Failed to update text: id={} (entity not found)", node_id);
        return;
    };

    commands
        .entity(entity)
        .insert(Text::new(content.to_string()));
    log::debug!("Updated text: id={} content={}", node_id, content);
}

/// Destroy a node and its descendants, purging ReactContext maps
fn handle_destroy_node(
    commands: &mut Commands,
    context_entity: Entity,
    context: &mut ReactContext,
    entity_map: &ReactEntityMap,
    node_id: u64,
) {
    let Some(entity) = context.nodes.remove(&node_id) else {
        // Already destroyed (e.g. removeChild + detachDeletedInstance)
        return;
    };

    components_registry::forget_node(entity_map, node_id);
    let entity_map = entity_map.clone();

    // Purge descendant node_id mappings and recursively despawn the entity tree.
    // Children relationships are only readable once commands are applied, so defer.
    commands.queue(move |world: &mut World| {
        let mut subtree = Vec::new();
        collect_entity_subtree(world, entity, &mut subtree);

        if let Some(mut ctx) = world.get_mut::<ReactContext>(context_entity) {
            let removed: bevy::platform::collections::HashSet<_> =
                subtree.iter().copied().collect();
            ctx.nodes.retain(|_, mapped| !removed.contains(mapped));
        }

        components_registry::forget_entities(&entity_map, &subtree);

        if world.get_entity(entity).is_ok() {
            world.entity_mut(entity).despawn();
        }

        log::debug!(
            "Destroyed node: id={} entity={:?} (subtree size={})",
            node_id,
            entity,
            subtree.len()
        );
    });
}

fn collect_entity_subtree(world: &World, entity: Entity, out: &mut Vec<Entity>) {
    let mut index = out.len();
    out.push(entity);
    while let Some(&current) = out.get(index) {
        if let Some(children) = world.get::<Children>(current) {
            out.extend(children.iter());
        }
        index += 1;
    }
}

/// Insert a child before another child in a parent
fn handle_insert_before(
    commands: &mut Commands,
    context: &ReactContext,
    parent_id: u64,
    child_id: u64,
    before_id: u64,
) {
    let parent_entity = if parent_id == 0 {
        context.root
    } else {
        context.nodes.get(&parent_id).copied()
    };

    let child_entity = context.nodes.get(&child_id).copied();
    let before_entity = context.nodes.get(&before_id).copied();

    match (parent_entity, child_entity, before_entity) {
        (Some(parent), Some(child), Some(before)) => {
            // First remove child from current parent if it has one
            commands.entity(child).remove_parent_in_place();
            // Find the index of before_entity among parent's children and insert there
            commands.queue(move |world: &mut World| {
                let children: Vec<Entity> = world
                    .entity(parent)
                    .get::<Children>()
                    .map(|c| c.iter().collect())
                    .unwrap_or_default();

                let index = children
                    .iter()
                    .position(|&e| e == before)
                    .unwrap_or(children.len());

                world.entity_mut(parent).insert_children(index, &[child]);
                refresh_inheritance(world, child);
            });
            log::debug!(
                "Inserted child {} before {} in parent {}",
                child_id,
                before_id,
                parent_id
            );
        }
        _ => {
            log::warn!(
                "Failed to insert before: parent_id={} child_id={} before_id={} (entities not found)",
                parent_id,
                child_id,
                before_id
            );
        }
    }
}

/// Clear root children only.
///
/// Must not drain the whole `ReactContext.nodes` map: concurrent React calls
/// `ClearContainer` after creating the new tree but before attaching it to the
/// root, so a full drain despawns the in-flight mount (blank first frame).
fn handle_clear_container(
    commands: &mut Commands,
    context_entity: Entity,
    context: &mut ReactContext,
    entity_map: &ReactEntityMap,
) {
    let root = context.root.unwrap_or(context_entity);
    let entity_map = entity_map.clone();

    // Defer so we can read `Children` after prior spawn/attach commands apply.
    commands.queue(move |world: &mut World| {
        let children: Vec<Entity> = world
            .get_entity(root)
            .ok()
            .and_then(|e| e.get::<Children>().map(|c| c.iter().collect()))
            .unwrap_or_default();

        if children.is_empty() {
            log::debug!("Cleared container: root had no children (no-op)");
            return;
        }

        let mut subtree = Vec::new();
        for &child in &children {
            collect_entity_subtree(world, child, &mut subtree);
        }
        let removed: bevy::platform::collections::HashSet<_> = subtree.iter().copied().collect();
        if let Some(mut ctx) = world.get_mut::<ReactContext>(context_entity) {
            ctx.nodes.retain(|_, entity| !removed.contains(entity));
        }
        components_registry::forget_entities(&entity_map, &subtree);

        for entity in children {
            if world.get_entity(entity).is_ok() {
                world.entity_mut(entity).despawn();
            }
        }
        log::debug!("Cleared container: despawned root children only");
    });
}

/// Inspect the entity when the command runs. A text node can be created and
/// updated in one commit, before the next ECS query sees the Text component.
fn queue_props(
    commands: &mut Commands,
    entity: Entity,
    props: NodeProps,
    fallback: Option<&Handle<Font>>,
) {
    let fallback = fallback.cloned();
    sync_react_style_state(commands, entity, props.style.as_ref());
    commands.queue(move |world: &mut World| {
        if world.get_entity(entity).is_err() {
            return;
        }
        if let Some(content) = props.content
            && let Some(mut text) = world.get_mut::<Text>(entity)
        {
            text.set_if_neq(Text::new(content));
        }
        if let Some(path) = props.src.or(props.image) {
            let image = world.resource::<AssetServer>().load(path);
            world.entity_mut(entity).insert(ImageNode::new(image));
        }
        apply_style(world, entity, &props.style.unwrap_or_default(), fallback);
    });
}
