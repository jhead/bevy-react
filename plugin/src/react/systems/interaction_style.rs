//! One application path for initial styles, updates and host interaction states.
//! Colors are cached before opacity so reparenting and fades never compound alpha.
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::text::{Justify, LineBreak, LineHeight};
use bevy::ui::widget::NodeImageMode;
use bevy::ui::{Checked, FocusPolicy, Gradient, Val2, widget::TextShadow};

use super::types::{FocusedNode, ReactNode, ReactStyleState, ReactTextNode};
use crate::react::style::{
    PointerEvents, StyleProps, StyleTransitions, json_to_style, parse_color, parse_hue, parse_val,
    resolve_interaction_style, style_font_family, style_image_mode, style_line_break,
    style_line_height, style_opacity, style_pointer_events, style_text_align, style_text_shadow,
    style_tint, style_to_background_gradient, style_to_border_color, style_to_border_radius,
    style_to_box_shadow,
};

/// Resolved values that can be interpolated without reparsing CSS on each frame.
#[derive(Clone, Copy, Debug)]
struct Frame {
    background: Color,
    border: BorderColor,
    color: Option<Color>,
    tint: Color,
    opacity: f32,
    scale: f32,
    rotation: f32,
    translation: Val2,
}

impl Frame {
    fn from_props(props: &StyleProps) -> Self {
        let offset = |value: &Option<crate::react::style::CssValue>| {
            value.as_ref().map_or(Val::ZERO, |v| parse_val(&v.0))
        };
        Self {
            background: props
                .background_color
                .as_deref()
                .and_then(parse_color)
                .unwrap_or(Color::NONE),
            border: style_to_border_color(props).unwrap_or_default(),
            color: props.color.as_deref().and_then(parse_color),
            tint: style_tint(props).unwrap_or(Color::WHITE),
            opacity: style_opacity(props).unwrap_or(1.0),
            scale: props.scale.unwrap_or(1.0),
            rotation: props
                .rotate
                .as_ref()
                .and_then(|v| parse_hue(&v.0))
                .unwrap_or(0.0),
            translation: Val2::new(offset(&props.translate_x), offset(&props.translate_y)),
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Tween {
    from: Frame,
    to: Frame,
    elapsed: f32,
}

fn blend_color(from: Color, to: Color, t: f32) -> Color {
    if t >= 1. {
        return to;
    }
    if t <= 0. {
        return from;
    }
    Color::Srgba(from.to_srgba().mix(&to.to_srgba(), t))
}

fn blend_length(from: Val, to: Val, t: f32) -> Val {
    match (from, to) {
        (Val::Px(a), Val::Px(b)) => Val::Px(a + (b - a) * t),
        (Val::Percent(a), Val::Percent(b)) => Val::Percent(a + (b - a) * t),
        _ => to,
    }
}

impl Tween {
    fn sample(&self, transition: &StyleTransitions, inherited_color: Color) -> (Frame, bool) {
        let mut running = false;
        let mut progress = |name, changed| {
            let t = transition.progress(name, self.elapsed);
            running |= changed && t < 1.;
            t
        };
        let from = self.from;
        let to = self.to;
        let mut frame = to;
        frame.background = blend_color(
            from.background,
            to.background,
            progress("backgroundColor", from.background != to.background),
        );
        let border = progress("borderColor", from.border != to.border);
        frame.border = BorderColor {
            top: blend_color(from.border.top, to.border.top, border),
            bottom: blend_color(from.border.bottom, to.border.bottom, border),
            left: blend_color(from.border.left, to.border.left, border),
            right: blend_color(from.border.right, to.border.right, border),
        };
        if from.color != to.color {
            let t = progress("color", true);
            if t < 1. {
                frame.color = Some(blend_color(
                    from.color.unwrap_or(inherited_color),
                    to.color.unwrap_or(inherited_color),
                    t,
                ));
            }
        }
        frame.tint = blend_color(from.tint, to.tint, progress("tint", from.tint != to.tint));
        frame.opacity = from.opacity
            + (to.opacity - from.opacity) * progress("opacity", from.opacity != to.opacity);
        frame.scale =
            from.scale + (to.scale - from.scale) * progress("scale", from.scale != to.scale);
        frame.rotation = from.rotation
            + (to.rotation - from.rotation) * progress("rotate", from.rotation != to.rotation);
        frame.translation.x = blend_length(
            from.translation.x,
            to.translation.x,
            progress("translateX", from.translation.x != to.translation.x),
        );
        frame.translation.y = blend_length(
            from.translation.y,
            to.translation.y,
            progress("translateY", from.translation.y != to.translation.y),
        );
        (if running { frame } else { to }, running)
    }
}

/// The subset that passes through React containers to descendants.
#[derive(Clone, PartialEq, Component)]
struct Inherited {
    opacity: f32,
    color: Color,
    font: TextFont,
    justify: Justify,
    linebreak: LineBreak,
}

impl Default for Inherited {
    fn default() -> Self {
        Self {
            opacity: 1.,
            color: Color::WHITE,
            font: default(),
            justify: default(),
            linebreak: default(),
        }
    }
}

#[derive(Component, Clone)]
struct LocalPaint {
    frame: Frame,
    fallback: Option<Handle<Font>>,
    font: Option<Handle<Font>>,
    size: Option<f32>,
    line_height: Option<LineHeight>,
    justify: Option<Justify>,
    linebreak: Option<LineBreak>,
    shadow: Option<BoxShadow>,
    text_shadow: Option<TextShadow>,
    gradient: Option<BackgroundGradient>,
}

fn inherited_parent(world: &World, entity: Entity) -> Option<&Inherited> {
    world
        .get::<ChildOf>(entity)
        .and_then(|p| world.get::<Inherited>(p.parent()))
}

/// Re-evaluate only the subtree affected by a change to inherited styles.
pub(super) fn refresh_inheritance(world: &mut World, entity: Entity) {
    let mut stack = vec![entity];
    while let Some(current) = stack.pop() {
        let Some(paint) = world.get::<LocalPaint>(current).cloned() else {
            continue;
        };
        let mut inherited = inherited_parent(world, current)
            .cloned()
            .unwrap_or_else(|| {
                let mut initial = Inherited::default();
                if let Some(font) = paint.fallback {
                    initial.font.font = font;
                }
                initial
            });
        let frame = paint.frame;
        inherited.opacity *= frame.opacity;
        if let Some(color) = frame.color {
            inherited.color = color;
        }
        if let Some(font) = paint.font {
            inherited.font.font = font;
        }
        if let Some(size) = paint.size {
            inherited.font.font_size = size;
        }
        if let Some(lh) = paint.line_height {
            inherited.font.line_height = lh;
        }
        if let Some(justify) = paint.justify {
            inherited.justify = justify;
        }
        if let Some(linebreak) = paint.linebreak {
            inherited.linebreak = linebreak;
        }
        let alpha = |c: Color| c.with_alpha(c.alpha() * inherited.opacity);
        let mut node = world.entity_mut(current);
        let border = frame.border;
        node.insert((
            BackgroundColor(alpha(frame.background)),
            BorderColor {
                top: alpha(border.top),
                bottom: alpha(border.bottom),
                left: alpha(border.left),
                right: alpha(border.right),
            },
            UiTransform {
                scale: Vec2::splat(frame.scale),
                rotation: Rot2::degrees(frame.rotation),
                translation: frame.translation,
            },
        ));
        if let Some(mut shadow) = paint.shadow {
            for layer in &mut shadow.0 {
                layer.color = alpha(layer.color);
            }
            node.insert(shadow);
        } else if node.contains::<BoxShadow>() {
            node.remove::<BoxShadow>();
        }
        if let Some(mut gradient) = paint.gradient {
            for layer in &mut gradient.0 {
                if let Gradient::Linear(linear) = layer {
                    for stop in &mut linear.stops {
                        stop.color = alpha(stop.color);
                    }
                }
            }
            node.insert(gradient);
        } else if node.contains::<BackgroundGradient>() {
            node.remove::<BackgroundGradient>();
        }
        if let Some(mut image) = node.get_mut::<ImageNode>()
            && image.color != alpha(frame.tint)
        {
            image.color = alpha(frame.tint);
        }
        if node.contains::<ReactTextNode>() {
            node.insert(TextColor(alpha(inherited.color)));
            // Preserve required components. Avoid invalidating glyph layout on color-only frames.
            if node.get::<TextFont>() != Some(&inherited.font) {
                node.insert(inherited.font.clone());
            }
            if node.get::<TextLayout>().is_none_or(|layout| {
                layout.justify != inherited.justify || layout.linebreak != inherited.linebreak
            }) {
                node.insert(TextLayout::new(inherited.justify, inherited.linebreak));
            }
            if let Some(mut shadow) = paint.text_shadow {
                shadow.color = alpha(shadow.color);
                node.insert(shadow);
            } else if node.contains::<TextShadow>() {
                node.remove::<TextShadow>();
            }
        }
        if node.get::<Inherited>() != Some(&inherited) {
            node.insert(inherited);
            if let Some(children) = node.get::<Children>() {
                stack.extend(children.iter());
            }
        }
    }
}

pub(super) fn apply_style(
    world: &mut World,
    entity: Entity,
    props: &StyleProps,
    fallback: Option<Handle<Font>>,
) {
    set_style(world, entity, props, fallback, Frame::from_props(props));
}

/// Distinguish an image owned by a panel style from the source of an Image element.
#[derive(Component)]
struct BackgroundAsset;

fn background_asset(world: &World, entity: Entity, props: &StyleProps) -> Option<Handle<Image>> {
    if world.get::<ReactTextNode>(entity).is_some()
        || (world.get::<ImageNode>(entity).is_some()
            && world.get::<BackgroundAsset>(entity).is_none())
    {
        return None;
    }
    let path = props.background_image.as_deref()?.trim();
    if path.is_empty() || path.eq_ignore_ascii_case("none") || path.contains('(') {
        return None;
    }
    let path = bevy::asset::AssetPath::try_parse(path).ok()?.into_owned();
    Some(world.resource::<AssetServer>().load(path))
}

fn set_style(
    world: &mut World,
    entity: Entity,
    props: &StyleProps,
    fallback: Option<Handle<Font>>,
    frame: Frame,
) {
    let paint = LocalPaint {
        frame,
        fallback,
        font: style_font_family(props).map(|path| world.resource::<AssetServer>().load(path)),
        size: props
            .font_size
            .as_ref()
            .and_then(|v| match parse_val(&v.0) {
                Val::Px(px) => Some(px),
                _ => None,
            }),
        line_height: style_line_height(props),
        justify: style_text_align(props),
        linebreak: style_line_break(props),
        text_shadow: style_text_shadow(props),
        shadow: style_to_box_shadow(props),
        gradient: style_to_background_gradient(props),
    };
    let background = background_asset(world, entity, props);
    let Ok(mut node) = world.get_entity_mut(entity) else {
        return;
    };
    let layout = json_to_style(props);
    let visibility = if layout.display == Display::None {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };
    if node.get::<Node>() != Some(&layout) {
        node.insert(layout);
    }
    node.insert((
        paint,
        visibility,
        style_to_border_radius(props).unwrap_or_default(),
        ZIndex(props.z_index.unwrap_or_default()),
    ));
    match style_pointer_events(props) {
        Some(PointerEvents::None) => {
            node.insert((Pickable::IGNORE, FocusPolicy::Pass));
        }
        policy => {
            if node.contains::<Pickable>() {
                node.remove::<Pickable>();
            }
            node.insert(if policy.is_some() {
                FocusPolicy::Block
            } else {
                FocusPolicy::default()
            });
        }
    }
    if let Some(handle) = background {
        let mut image = ImageNode::new(handle);
        image.image_mode = style_image_mode(props).unwrap_or(NodeImageMode::Stretch);
        node.insert((image, BackgroundAsset));
    } else if node.contains::<BackgroundAsset>() {
        node.remove::<(ImageNode, BackgroundAsset)>();
    } else if let Some(mut image) = node.get_mut::<ImageNode>() {
        image.image_mode = style_image_mode(props).unwrap_or_default();
    }
    refresh_inheritance(world, entity);
}

/// Apply changed interaction styles and advance active transitions. Settled nodes
/// do no parsing, allocation or ECS writes.
#[allow(clippy::type_complexity)]
pub fn apply_interaction_styles(
    mut commands: Commands,
    time: Res<Time>,
    focused: Res<FocusedNode>,
    mut query: Query<(
        Entity,
        Option<&Interaction>,
        Option<&Hovered>,
        Has<Checked>,
        &ReactNode,
        &mut ReactStyleState,
    )>,
) {
    let dt = time.delta_secs();
    for (entity, input, hovered, checked, node, mut state) in &mut query {
        // Legacy Bevy Interaction may still report hits through FocusPolicy::Pass.
        let ignore = state
            .base
            .pointer_events
            .as_deref()
            .is_some_and(|s| s.trim().eq_ignore_ascii_case("none"));
        let interaction = if ignore {
            Interaction::None
        } else {
            input.copied().unwrap_or_default()
        };
        let is_focused = focused
            .entity
            .map_or(focused.node_id == Some(node.node_id), |id| id == entity);
        let is_hovered = !ignore && hovered.is_some_and(|h| h.get());
        let flags = (interaction, is_focused, checked, is_hovered);
        let changed = state.anim.flags != flags;
        if !changed && state.anim.tween.is_none() {
            continue;
        }
        state.anim.flags = flags;
        let props = changed.then(|| {
            Box::new(resolve_interaction_style(
                &state.base,
                state.hover.as_ref(),
                state.pressed.as_ref(),
                state.focused.as_ref(),
                state.checked.as_ref(),
                interaction,
                is_focused,
                checked,
                is_hovered,
            ))
        });
        commands.queue(move |world: &mut World| {
            let Some(paint) = world.get::<LocalPaint>(entity) else {
                return;
            };
            let fallback = paint.fallback.clone();
            let from = paint.frame;
            let inherited_color = inherited_parent(world, entity).map_or(Color::WHITE, |s| s.color);
            let Some(mut state) = world.get_mut::<ReactStyleState>(entity) else {
                return;
            };
            let tween = if let Some(props) = props.as_ref() {
                Tween {
                    from,
                    to: Frame::from_props(props),
                    elapsed: 0.,
                }
            } else if let Some(mut tween) = state.anim.tween.take() {
                tween.elapsed += dt;
                tween
            } else {
                return;
            };
            let (frame, running) = tween.sample(&state.transition, inherited_color);
            state.anim.tween = running.then_some(tween);
            if let Some(props) = props {
                set_style(world, entity, &props, fallback, frame);
            } else {
                world.get_mut::<LocalPaint>(entity).unwrap().frame = frame;
                refresh_inheritance(world, entity);
            }
        });
    }
}

/// Insert or remove host interaction state when React replaces a style.
pub fn sync_react_style_state(commands: &mut Commands, entity: Entity, style: Option<&StyleProps>) {
    match style {
        Some(props) if props.has_interaction_styles() => {
            commands
                .entity(entity)
                .insert(ReactStyleState::from_props(props));
        }
        _ => {
            commands.entity(entity).remove::<ReactStyleState>();
        }
    }
}
