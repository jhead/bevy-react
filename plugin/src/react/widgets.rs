//! Headless Bevy UI widgets (`bevy_ui_widgets`) bridged to React.
//!
//! Host owns interaction (drag, activate, focus). React owns look via styles and
//! receives `change` / `click` events through [`ReactEventQueue`].

use bevy::a11y::AccessibilityNode;
use bevy::input::keyboard::KeyboardInput;
use bevy::input_focus::InputDispatchPlugin;
use bevy::picking::hover::Hovered;
use bevy::picking::pointer::PointerId;
use bevy::prelude::*;
use bevy::ui::{Checked, InteractionDisabled, Pressed, UiGlobalTransform, UiScale};
use bevy::ui_widgets::{
    Activate, Button as WidgetButton, Checkbox, CoreSliderDragState, Slider, SliderRange,
    SliderStep, SliderThumb, SliderValue, ValueChange, observe,
};
use serde::Deserialize;
use serde_json::json;

use crate::react::event_queue::ReactEventQueue;
use crate::react::systems::{
    Focusable, FocusedNode, ReactNode, ReactRoot, apply_focus_requests, handle_keyboard_input,
    process_react_messages,
};

/// Widget props parsed from the React props JSON (not style.rs).
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WidgetProps {
    value: Option<f32>,
    min: Option<f32>,
    max: Option<f32>,
    step: Option<f32>,
    checked: Option<bool>,
    disabled: Option<bool>,
    /// `"horizontal"` (default) or `"vertical"`.
    orientation: Option<String>,
}

fn parse_widget_props(props_json: &str) -> WidgetProps {
    serde_json::from_str(props_json).unwrap_or_default()
}

fn find_root_id(
    entity: Entity,
    parents: &Query<&ChildOf>,
    roots: &Query<&ReactRoot>,
) -> Option<String> {
    let mut current = Some(entity);
    while let Some(e) = current {
        if let Ok(root) = roots.get(e) {
            return Some(root.id.clone());
        }
        current = parents.get(e).ok().map(|c| c.parent());
    }
    None
}

fn apply_disabled(entity_commands: &mut EntityCommands, disabled: bool) {
    if disabled {
        entity_commands.insert(InteractionDisabled);
    } else {
        entity_commands.remove::<InteractionDisabled>();
    }
}

fn is_vertical_orientation(orientation: Option<&str>) -> bool {
    orientation.is_some_and(|o| o.eq_ignore_ascii_case("vertical"))
}

/// Bevy 0.17's Slider always handles the X axis. Vertical tracks use their
/// own drag observer and share the range, value and change event protocol.
#[derive(Component, Default)]
struct VerticalSlider {
    drag: Option<(PointerId, f32)>,
}

fn vertical_slider() -> impl Bundle {
    let mut node = accesskit::Node::new(accesskit::Role::Slider);
    node.set_orientation(accesskit::Orientation::Vertical);
    (
        VerticalSlider::default(),
        AccessibilityNode(node),
        Focusable,
    )
}

fn start_vertical_drag(
    mut event: On<Pointer<DragStart>>,
    mut sliders: Query<(&mut VerticalSlider, &SliderValue), Without<InteractionDisabled>>,
) {
    if event.button == PointerButton::Primary
        && let Ok((mut slider, value)) = sliders.get_mut(event.entity)
    {
        event.propagate(false);
        slider.drag.get_or_insert((event.pointer_id, value.0));
    }
}

#[allow(clippy::type_complexity)]
fn drag_vertical_slider(
    mut event: On<Pointer<Drag>>,
    sliders: Query<
        (
            &VerticalSlider,
            &SliderRange,
            &ComputedNode,
            &UiGlobalTransform,
        ),
        Without<InteractionDisabled>,
    >,
    thumbs: Query<&ComputedNode, With<SliderThumb>>,
    children: Query<&Children>,
    ui_scale: Res<UiScale>,
    mut commands: Commands,
) {
    let Ok((slider, range, node, transform)) = sliders.get(event.entity) else {
        return;
    };
    event.propagate(false);
    let Some((id, start)) = slider.drag else {
        return;
    };
    if id != event.pointer_id || event.button != PointerButton::Primary || range.span() <= 0.0 {
        return;
    }
    let thumb_height = children
        .iter_descendants(event.entity)
        .find_map(|e| thumbs.get(e).ok().map(|thumb| thumb.size().y))
        .unwrap_or_default();
    let travel = (node.size().y - thumb_height) * node.inverse_scale_factor() * ui_scale.0;
    let Some(inverse) = transform.try_inverse() else {
        return;
    };
    if travel > 0.0 {
        // Pointer distances grow downward. Match the fill's bottom-up axis.
        let dy = inverse.transform_vector2(event.distance).y;
        let value = range.clamp(start - dy * range.span() / travel);
        commands.trigger(ValueChange {
            source: event.entity,
            value,
        });
    }
}

fn end_vertical_drag(mut event: On<Pointer<DragEnd>>, mut sliders: Query<&mut VerticalSlider>) {
    if event.button == PointerButton::Primary
        && let Ok(mut slider) = sliders.get_mut(event.entity)
        && slider.drag.is_some_and(|(id, _)| id == event.pointer_id)
    {
        event.propagate(false);
        slider.drag = None;
    }
}

fn cancel_vertical_drag(event: On<Pointer<Cancel>>, mut sliders: Query<&mut VerticalSlider>) {
    // A touch may be cancelled after moving away from the original hit target.
    for mut slider in &mut sliders {
        if slider.drag.is_some_and(|(id, _)| id == event.pointer_id) {
            slider.drag = None;
        }
    }
}

#[allow(clippy::type_complexity)]
fn vertical_slider_keys(
    mut keys: MessageReader<KeyboardInput>,
    focused: Res<FocusedNode>,
    sliders: Query<
        (&SliderValue, &SliderRange, &SliderStep),
        (With<VerticalSlider>, Without<InteractionDisabled>),
    >,
    mut commands: Commands,
) {
    let target = focused
        .entity
        .and_then(|entity| sliders.get(entity).ok().map(|props| (entity, props)));
    let Some((source, (value, range, step))) = target else {
        keys.clear();
        return;
    };
    let mut next = value.0;
    for key in keys.read().filter(|key| key.state.is_pressed()) {
        next = match key.key_code {
            KeyCode::ArrowUp => range.clamp(next + step.0),
            KeyCode::ArrowDown => range.clamp(next - step.0),
            KeyCode::Home => range.start(),
            KeyCode::End => range.end(),
            _ => continue,
        };
        commands.trigger(ValueChange {
            source,
            value: next,
        });
    }
}

/// Register widget plugins required for headless controls.
pub fn add_widget_plugins(app: &mut App) {
    use bevy::ui_widgets::{
        ButtonPlugin, CheckboxPlugin, RadioGroupPlugin, ScrollbarPlugin, SliderPlugin,
    };

    // The host may already use UiWidgetsPlugins or a subset of its plugins.
    fn add_if_missing<P: Plugin>(app: &mut App, plugin: P) {
        if !app.is_plugin_added::<P>() {
            app.add_plugins(plugin);
        }
    }
    add_if_missing(app, ButtonPlugin);
    add_if_missing(app, CheckboxPlugin);
    add_if_missing(app, RadioGroupPlugin);
    add_if_missing(app, ScrollbarPlugin);
    add_if_missing(app, SliderPlugin);
    add_if_missing(app, InputDispatchPlugin);
    app.add_observer(start_vertical_drag)
        .add_observer(drag_vertical_slider)
        .add_observer(end_vertical_drag)
        .add_observer(cancel_vertical_drag)
        .add_systems(
            Update,
            vertical_slider_keys
                .after(apply_focus_requests)
                .before(handle_keyboard_input),
        );
    app.add_systems(
        Update,
        sync_slider_thumb_positions.after(process_react_messages),
    );
}

/// Attach headless [`WidgetButton`] alongside the legacy UI `Button` marker.
///
/// Pointer clicks still flow through Interaction → `input.rs`. [`Activate`] from
/// pointer arrives while [`Pressed`] is still present (deferred remove) and is
/// skipped here; keyboard Enter/Space Activate has no [`Pressed`] and becomes
/// React `click` (no double-fire).
pub fn insert_button_widget(entity_commands: &mut EntityCommands) {
    entity_commands.insert((
        WidgetButton,
        Hovered::default(),
        observe(forward_button_activate),
    ));
}

/// Attach the chosen slider axis and forward [`ValueChange<f32>`].
pub fn insert_slider_widget(entity_commands: &mut EntityCommands, props_json: &str) {
    let props = parse_widget_props(props_json);
    let min = props.min.unwrap_or(0.0);
    let max = props.max.unwrap_or(1.0).max(min);
    let value = props.value.unwrap_or(min).clamp(min, max);
    let step = props.step.unwrap_or(1.0);
    if is_vertical_orientation(props.orientation.as_deref()) {
        entity_commands.insert(vertical_slider());
    } else {
        entity_commands.insert(Slider::default());
    }

    entity_commands.insert((
        SliderValue(value),
        SliderRange::new(min, max),
        SliderStep(step),
        Hovered::default(),
        observe(forward_slider_change),
    ));

    apply_disabled(entity_commands, props.disabled.unwrap_or(false));
}

/// Attach headless [`Checkbox`] and forward [`ValueChange<bool>`].
pub fn insert_checkbox_widget(entity_commands: &mut EntityCommands, props_json: &str) {
    let props = parse_widget_props(props_json);

    entity_commands.insert((
        Checkbox,
        Hovered::default(),
        observe(forward_checkbox_change),
    ));

    if props.checked.unwrap_or(false) {
        entity_commands.insert(Checked);
    }

    apply_disabled(entity_commands, props.disabled.unwrap_or(false));
}

/// Mark a descendant as the slider thumb (required for drag hit-testing).
pub fn insert_slider_thumb(entity_commands: &mut EntityCommands) {
    entity_commands.insert(SliderThumb);
}

/// Sync widget state components from an updated React props JSON.
pub fn sync_widget_props(commands: &mut Commands, entity: Entity, props_json: String) {
    commands.queue(move |world: &mut World| {
        let props = parse_widget_props(&props_json);
        let Ok(mut entity_mut) = world.get_entity_mut(entity) else {
            return;
        };

        let was_vertical = entity_mut.contains::<VerticalSlider>();
        if was_vertical || entity_mut.contains::<Slider>() {
            let min = props.min.unwrap_or_else(|| {
                entity_mut
                    .get::<SliderRange>()
                    .map(|r| r.start())
                    .unwrap_or(0.0)
            });
            let max = props
                .max
                .unwrap_or_else(|| {
                    entity_mut
                        .get::<SliderRange>()
                        .map(|r| r.end())
                        .unwrap_or(1.0)
                })
                .max(min);
            let step = props
                .step
                .unwrap_or_else(|| entity_mut.get::<SliderStep>().map(|s| s.0).unwrap_or(1.0));
            let vertical = is_vertical_orientation(props.orientation.as_deref());
            if vertical != was_vertical {
                if vertical {
                    entity_mut
                        .remove::<(Slider, CoreSliderDragState)>()
                        .insert(vertical_slider());
                } else {
                    entity_mut
                        .remove::<(VerticalSlider, Focusable)>()
                        .insert(Slider::default());
                }
            }
            if props.disabled.unwrap_or(false)
                && let Some(mut slider) = entity_mut.get_mut::<VerticalSlider>()
            {
                slider.drag = None;
            }
            let dragging = entity_mut
                .get::<CoreSliderDragState>()
                .is_some_and(|d| d.dragging)
                || entity_mut
                    .get::<VerticalSlider>()
                    .is_some_and(|s| s.drag.is_some());
            entity_mut.insert((SliderRange::new(min, max), SliderStep(step)));

            // Avoid stomping the live drag value with a stale controlled prop.
            if !dragging {
                let value = props
                    .value
                    .unwrap_or_else(|| entity_mut.get::<SliderValue>().map(|v| v.0).unwrap_or(min));
                entity_mut.insert(SliderValue(value.clamp(min, max)));
            }

            if props.disabled.unwrap_or(false) {
                entity_mut.insert(InteractionDisabled);
            } else {
                entity_mut.remove::<InteractionDisabled>();
            }
        }

        if entity_mut.contains::<Checkbox>() {
            let checked = props.checked.unwrap_or(false);
            if checked {
                entity_mut.insert(Checked);
            } else {
                entity_mut.remove::<Checked>();
            }

            if props.disabled.unwrap_or(false) {
                entity_mut.insert(InteractionDisabled);
            } else {
                entity_mut.remove::<InteractionDisabled>();
            }
        }
    });
}

/// Keyboard Activate → React `click`. Pointer Activate is ignored (see [`insert_button_widget`]).
fn forward_button_activate(
    activate: On<Activate>,
    pressed: Query<Has<Pressed>>,
    event_queue: Res<ReactEventQueue>,
    nodes: Query<&ReactNode>,
    parents: Query<&ChildOf>,
    roots: Query<&ReactRoot>,
) {
    // Pointer path: Activate is triggered while `Pressed` is still visible to this
    // query (Release's remove is deferred). Keyboard Enter/Space never inserts Pressed.
    if pressed.get(activate.entity).unwrap_or(false) {
        return;
    }

    let Ok(node) = nodes.get(activate.entity) else {
        return;
    };
    let Some(root_id) = find_root_id(activate.entity, &parents, &roots) else {
        return;
    };
    event_queue.push_event(root_id, node.node_id, "click", json!({}));
}

fn forward_slider_change(
    change: On<ValueChange<f32>>,
    mut commands: Commands,
    event_queue: Res<ReactEventQueue>,
    nodes: Query<&ReactNode>,
    parents: Query<&ChildOf>,
    roots: Query<&ReactRoot>,
) {
    // Keep host value in sync during drag (external React state catches up via events).
    commands
        .entity(change.source)
        .insert(SliderValue(change.value));

    let Ok(node) = nodes.get(change.source) else {
        return;
    };
    let Some(root_id) = find_root_id(change.source, &parents, &roots) else {
        return;
    };
    event_queue.push_event(
        root_id,
        node.node_id,
        "change",
        json!({ "value": change.value }),
    );
}

fn forward_checkbox_change(
    change: On<ValueChange<bool>>,
    mut commands: Commands,
    event_queue: Res<ReactEventQueue>,
    nodes: Query<&ReactNode>,
    parents: Query<&ChildOf>,
    roots: Query<&ReactRoot>,
) {
    if change.value {
        commands.entity(change.source).insert(Checked);
    } else {
        commands.entity(change.source).remove::<Checked>();
    }

    let Ok(node) = nodes.get(change.source) else {
        return;
    };
    let Some(root_id) = find_root_id(change.source, &parents, &roots) else {
        return;
    };
    event_queue.push_event(
        root_id,
        node.node_id,
        "change",
        json!({ "value": change.value }),
    );
}

/// Position slider thumbs from host [`SliderValue`] (smooth drag without waiting on React).
///
/// Travel is expected to be inset by thumb size on the trailing edge so percent
/// positions match Bevy's drag math (full track minus thumb).
#[allow(clippy::type_complexity)]
fn sync_slider_thumb_positions(
    sliders: Query<
        (Entity, &SliderValue, &SliderRange, Has<VerticalSlider>),
        (Or<(With<Slider>, With<VerticalSlider>)>, With<ReactNode>),
    >,
    children: Query<&Children>,
    mut thumbs: Query<&mut Node, With<SliderThumb>>,
) {
    for (slider_ent, value, range, vertical) in &sliders {
        let pct = range.thumb_position(value.0) * 100.0;
        for child in children.iter_descendants(slider_ent) {
            if let Ok(mut thumb_node) = thumbs.get_mut(child) {
                if vertical {
                    // Preserve the author's horizontal centering.
                    thumb_node.top = Val::Percent(100.0 - pct);
                    thumb_node.bottom = Val::Auto;
                } else {
                    thumb_node.left = Val::Percent(pct);
                    thumb_node.right = Val::Auto;
                    // Keep author-provided vertical centering (`top`) intact.
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::camera::NormalizedRenderTarget;
    use bevy::picking::{backend::HitData, pointer::Location};

    fn slider_fixture() -> (App, Entity, Entity) {
        let mut app = App::new();
        app.add_plugins(bevy::input::InputPlugin)
            .init_resource::<FocusedNode>()
            .init_resource::<ReactEventQueue>()
            .init_resource::<UiScale>();
        add_widget_plugins(&mut app);
        let world = app.world_mut();
        world.spawn(Window::default());
        let root = world
            .spawn(ReactRoot {
                id: "controls".into(),
            })
            .id();
        let track = world
            .spawn((
                Node::default(),
                ComputedNode {
                    size: Vec2::new(60.0, 220.0),
                    inverse_scale_factor: 0.5,
                    ..default()
                },
                ReactNode { node_id: 7 },
                ChildOf(root),
            ))
            .id();
        insert_slider_widget(
            &mut world.commands().entity(track),
            r#"{"orientation":"vertical","min":0,"max":100,"value":50,"step":5}"#,
        );
        let travel = world.spawn(ChildOf(track)).id();
        let thumb = world
            .spawn((
                SliderThumb,
                Node {
                    left: Val::Px(-2.0),
                    ..default()
                },
                ComputedNode {
                    size: Vec2::splat(20.0),
                    ..default()
                },
                ChildOf(travel),
            ))
            .id();
        world.flush();
        (app, track, thumb)
    }

    fn drag(world: &mut World, target: Entity, distance: Vec2) {
        let location = Location {
            target: NormalizedRenderTarget::None {
                width: 800,
                height: 600,
            },
            position: Vec2::ZERO,
        };
        let button = PointerButton::Primary;
        let hit = HitData::new(Entity::PLACEHOLDER, 0.0, None, None);
        world.trigger(Pointer::new(
            PointerId::Mouse,
            location.clone(),
            DragStart { button, hit },
            target,
        ));
        world.trigger(Pointer::new(
            PointerId::Mouse,
            location.clone(),
            Drag {
                button,
                distance,
                delta: distance,
            },
            target,
        ));
        world.trigger(Pointer::new(
            PointerId::Mouse,
            location,
            DragEnd { button, distance },
            target,
        ));
        world.flush();
    }

    #[test]
    fn vertical_drag_uses_usable_height_and_bubbles_from_thumb() {
        let (mut app, track, thumb) = slider_fixture();
        // 200 physical pixels of travel at 2x scale. Ignore the horizontal distance.
        drag(app.world_mut(), thumb, Vec2::new(500.0, -25.0));
        app.update();
        let world = app.world_mut();
        assert_eq!(world.get::<SliderValue>(track).unwrap().0, 75.0);
        let layout = world.get::<Node>(thumb).unwrap();
        assert_eq!(layout.top, Val::Percent(25.0));
        assert_eq!(layout.left, Val::Px(-2.0));
        let events = world.resource::<ReactEventQueue>().drain();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].root_id, "controls");
        assert_eq!(events[0].node_id, 7);
        assert_eq!(events[0].payload_json, r#"{"value":75.0}"#);

        drag(world, track, Vec2::new(0.0, 200.0));
        assert_eq!(world.get::<SliderValue>(track).unwrap().0, 0.0);
        world.entity_mut(track).insert(InteractionDisabled);
        drag(world, track, Vec2::new(0.0, -100.0));
        assert_eq!(world.get::<SliderValue>(track).unwrap().0, 0.0);
    }

    #[test]
    fn switching_orientation_restores_bevy_horizontal_drag() {
        let (mut app, track, thumb) = slider_fixture();
        let world = app.world_mut();
        sync_widget_props(
            &mut world.commands(),
            track,
            r#"{"orientation":"horizontal"}"#.into(),
        );
        world.flush();
        assert!(world.get::<Slider>(track).is_some());
        // 40 physical pixels of travel at 2x scale. Ignore the vertical distance.
        drag(world, thumb, Vec2::new(5.0, 200.0));
        assert_eq!(world.get::<SliderValue>(track).unwrap().0, 75.0);
        assert_eq!(world.resource::<ReactEventQueue>().drain().len(), 1);
    }

    #[test]
    fn vertical_keyboard_uses_the_focused_sliders_step() {
        let (mut app, track, _) = slider_fixture();
        let world = app.world_mut();
        world.resource_mut::<FocusedNode>().entity = Some(track);
        world.write_message(KeyboardInput {
            key_code: KeyCode::ArrowUp,
            logical_key: bevy::input::keyboard::Key::ArrowUp,
            state: bevy::input::ButtonState::Pressed,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
        app.update();
        assert_eq!(app.world().get::<SliderValue>(track).unwrap().0, 55.0);
    }
}
