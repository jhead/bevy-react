//! End-to-end style contracts between serialized props and Bevy components.
use bevy::prelude::*;
use bevy_react::{
    FocusedNode, ReactClient, ReactContext, ReactEntityMap, ReactMessageReceiver, ReactRoot,
    ReactRootMap, apply_interaction_styles, process_react_messages,
};

const ROOT_ID: &str = "test-root";

fn setup_app() -> (App, ReactClient) {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(AssetPlugin::default())
        .init_asset::<Image>()
        .init_resource::<ReactRootMap>()
        .init_resource::<ReactEntityMap>()
        .init_resource::<FocusedNode>()
        .add_systems(
            Update,
            (
                process_react_messages,
                ApplyDeferred,
                apply_interaction_styles,
            )
                .chain(),
        );

    let (client, receiver) = ReactClient::new();
    app.insert_resource(ReactMessageReceiver(receiver));

    let root_entity = app
        .world_mut()
        .spawn((
            ReactRoot {
                id: ROOT_ID.to_string(),
            },
            Node::default(),
            ReactContext {
                root: None,
                nodes: Default::default(),
            },
        ))
        .id();

    app.world_mut()
        .get_mut::<ReactContext>(root_entity)
        .unwrap()
        .root = Some(root_entity);
    app.world_mut()
        .resource_mut::<ReactRootMap>()
        .roots
        .insert(ROOT_ID.to_string(), root_entity);

    (app, client)
}

fn node_entity(app: &App, node_id: u64) -> Entity {
    let root = *app
        .world()
        .resource::<ReactRootMap>()
        .roots
        .get(ROOT_ID)
        .expect("root mapped");
    *app.world()
        .get::<ReactContext>(root)
        .expect("ReactContext")
        .nodes
        .get(&node_id)
        .unwrap_or_else(|| panic!("missing node_id={node_id}"))
}

use serde_json::{Value, json};
fn mount(kind: &str, style: Value) -> (App, Entity) {
    let (mut app, client) = setup_app();
    let id = client.create_node(
        ROOT_ID.into(),
        kind.into(),
        json!({"style":style,"content":"Label"}).to_string(),
    );
    client.append_child(ROOT_ID.into(), 0, id);
    app.update();
    let e = node_entity(&app, id);
    (app, e)
}
#[test]
fn panel_layout_and_effects() {
    let (app, e) = mount(
        "bevy-node",
        json!({"display":"grid","gridTemplateColumns":"repeat(3, 1fr)","padding":"8px 12px","gap":"4px 6px","borderRadius":"8px 4px","borderLeftColor":"red","boxShadow":"0 1px 4px #0008","backgroundImage":"linear-gradient(to right, red, blue)"}),
    );
    let panel = app.world().entity(e);
    let n = panel.get::<Node>().unwrap();
    assert_eq!(n.display, Display::Grid);
    assert_eq!(
        n.grid_template_columns,
        vec![RepeatedGridTrack::repeat_many::<RepeatedGridTrack>(
            3,
            vec![GridTrack::flex::<GridTrack>(1.)]
        )]
    );
    assert_eq!(n.padding.left, Val::Px(12.));
    assert_eq!(n.column_gap, Val::Px(6.));
    assert_eq!(panel.get::<BorderRadius>().unwrap().top_right, Val::Px(4.));
    assert_eq!(panel.get::<BorderColor>().unwrap().left.to_srgba().red, 1.);
    assert!(panel.contains::<BoxShadow>() && panel.contains::<BackgroundGradient>());
}
#[test]
fn text_layout() {
    let (app, e) = mount("bevy-text", json!({"width":160,"padding":12,"fontSize":20}));
    let label = app.world().entity(e);
    assert_eq!(label.get::<TextFont>().unwrap().font_size, 20.);
    let node = label.get::<Node>().unwrap();
    assert_eq!(node.width, Val::Px(160.));
    assert_eq!(node.padding.left, Val::Px(12.));
}
#[test]
fn text_passthrough() {
    let (app, e) = mount("bevy-text", json!({"pointerEvents":"none"}));
    assert_eq!(
        app.world().get::<bevy::ui::FocusPolicy>(e),
        Some(&bevy::ui::FocusPolicy::Pass)
    );
    assert!(
        app.world()
            .get::<Pickable>(e)
            .is_some_and(|p| !p.is_hoverable && !p.should_block_lower)
    );
}
#[test]
fn text_shadow() {
    let (app, e) = mount("bevy-text", json!({"textShadow":"2px 3px 0 black"}));
    assert!(
        app.world()
            .entity(e)
            .contains::<bevy::ui::widget::TextShadow>()
    );
}
#[test]
fn opacity_respects_alpha() {
    let (app, e) = mount(
        "bevy-node",
        json!({"opacity":0.5,"backgroundColor":"rgba(255,0,0,0.4)"}),
    );
    let a = app
        .world()
        .get::<BackgroundColor>(e)
        .unwrap()
        .0
        .to_srgba()
        .alpha;
    assert!((a - 0.2).abs() < 0.001, "effective alpha {a}");
}
#[test]
fn opacity_keeps_empty_panel_transparent() {
    let (app, e) = mount("bevy-node", json!({"opacity":0.5}));
    let bg = app
        .world()
        .get::<BackgroundColor>(e)
        .map(|bg| bg.0.to_srgba());
    assert!(bg.is_none_or(|c| c.alpha == 0.), "background {bg:?}");
}
#[test]
fn hover_resets() {
    let (mut app, e) = mount(
        "bevy-node",
        json!({"backgroundColor":"red","hover":{"backgroundColor":"blue","zIndex":9}}),
    );
    app.world_mut().entity_mut(e).insert(Interaction::Hovered);
    app.update();
    assert_eq!(
        app.world()
            .get::<BackgroundColor>(e)
            .unwrap()
            .0
            .to_srgba()
            .blue,
        1.
    );
    assert_eq!(app.world().get::<ZIndex>(e).unwrap().0, 9);
    app.world_mut().entity_mut(e).insert(Interaction::None);
    app.update();
    assert_eq!(
        app.world()
            .get::<BackgroundColor>(e)
            .unwrap()
            .0
            .to_srgba()
            .red,
        1.
    );
    assert_eq!(app.world().get::<ZIndex>(e).map_or(0, |z| z.0), 0);
}
#[test]
fn gradient_with_spaced_color() {
    let (app, e) = mount(
        "bevy-node",
        json!({"backgroundImage":"linear-gradient(to right, rgba(255, 0, 0, 0.5) 0%, blue 100%)"}),
    );
    assert!(app.world().entity(e).contains::<BackgroundGradient>());
}
#[test]
fn text_update_keeps_required_defaults() {
    let (mut app, client) = setup_app();
    let id = client.create_node(
        ROOT_ID.into(),
        "bevy-text".into(),
        json!({"content":"Score 0"}).to_string(),
    );
    client.append_child(ROOT_ID.into(), 0, id);
    app.update();
    let e = node_entity(&app, id);
    for i in 0..=1 {
        if i == 1 {
            client.update_node(ROOT_ID.into(), id, json!({"content":"Score 1"}).to_string());
            app.update();
        }
        let ent = app.world().entity(e);
        assert_eq!(ent.get::<Text>().unwrap().0, format!("Score {i}"));
        let present = (
            ent.contains::<TextLayout>(),
            ent.contains::<TextFont>(),
            ent.contains::<TextColor>(),
        );
        assert_eq!(
            present,
            (true, true, true),
            "required text components after step {i}"
        );
    }
}
#[test]
fn text_update_with_color_and_size_keeps_layout() {
    let (mut app, client) = setup_app();
    let props = |score| {
        json!({"content":format!("Score {score}"),"style":{"fontSize":18,"color":"#fff"}})
            .to_string()
    };
    let id = client.create_node(ROOT_ID.into(), "bevy-text".into(), props(0));
    client.append_child(ROOT_ID.into(), 0, id);
    app.update();
    let e = node_entity(&app, id);
    assert!(app.world().entity(e).contains::<TextLayout>());
    client.update_node(ROOT_ID.into(), id, props(1));
    app.update();
    assert_eq!(app.world().get::<Text>(e).unwrap().0, "Score 1");
    assert!(app.world().entity(e).contains::<TextLayout>());
}
#[test]
fn flex_update_and_clear() {
    let (mut app, client) = setup_app();
    let id=client.create_node(ROOT_ID.into(),"bevy-node".into(),json!({"style":{"padding":"8px 16px","backgroundColor":"blue","borderRadius":12,"flexDirection":"row"}}).to_string());
    client.append_child(ROOT_ID.into(), 0, id);
    app.update();
    let e = node_entity(&app, id);
    client.update_node(ROOT_ID.into(),id,json!({"style":{"width":"50%","flexDirection":"column","flexGrow":1,"alignItems":"center","justifyContent":"spaceBetween"}}).to_string());
    app.update();
    let ent = app.world().entity(e);
    let n = ent.get::<Node>().unwrap();
    assert_eq!(n.flex_direction, FlexDirection::Column);
    assert_eq!(n.flex_grow, 1.);
    assert_eq!(n.width, Val::Percent(50.));
    assert_eq!(n.align_items, AlignItems::Center);
    assert_eq!(n.justify_content, JustifyContent::SpaceBetween);
    assert_eq!(n.padding, UiRect::default());
    assert_eq!(
        ent.get::<BackgroundColor>(),
        Some(&BackgroundColor::default())
    );
    assert_eq!(ent.get::<BorderRadius>(), Some(&BorderRadius::default()));
}

#[test]
fn nested_alpha_and_typography_follow_updates_and_reparenting() {
    use bevy::text::{Justify, LineBreak};
    let (mut app, client) = setup_app();
    let panel=client.create_node(ROOT_ID.into(),"bevy-node".into(),
        json!({"style":{"opacity":0.5,"fontSize":24,"color":"rgba(255,0,0,0.8)","lineBreak":"nowrap"}}).to_string());
    let child = client.create_node(
        ROOT_ID.into(),
        "bevy-text".into(),
        json!({"content":"Score","style":{"textAlign":"right","opacity":"50%"}}).to_string(),
    );
    // React builds children before attaching the subtree to the main container.
    client.append_child(ROOT_ID.into(), panel, child);
    client.append_child(ROOT_ID.into(), 0, panel);
    app.update();
    let label = node_entity(&app, child);
    let color = |app: &App| app.world().get::<TextColor>(label).unwrap().0.to_srgba();
    assert!((color(&app).alpha - 0.2).abs() < 0.001);
    assert_eq!(app.world().get::<TextFont>(label).unwrap().font_size, 24.);
    let layout = app.world().get::<TextLayout>(label).unwrap();
    assert_eq!(layout.justify, Justify::Right);
    assert_eq!(layout.linebreak, LineBreak::NoWrap);
    client.update_node(
        ROOT_ID.into(),
        panel,
        json!({"style":{"fontSize":16,"color":"blue","opacity":0.8}}).to_string(),
    );
    app.update();
    assert!((color(&app).alpha - 0.4).abs() < 0.001);
    assert_eq!(color(&app).blue, 1.);
    assert_eq!(app.world().get::<TextFont>(label).unwrap().font_size, 16.);
    client.append_child(ROOT_ID.into(), 0, child);
    app.update();
    assert!((color(&app).alpha - 0.5).abs() < 0.001);
    assert!(color(&app).red > 0.99);
}

#[test]
fn transforms_tween_and_stop_writing_at_rest() {
    use bevy::time::TimeUpdateStrategy;
    let (mut app, e) = mount(
        "bevy-node",
        json!({
            "transition":"scale 100ms ease-out 50ms, translateY 100ms",
            "hover":{"scale":2,"translateY":20,"rotate":"0.25turn"}
        }),
    );
    app.insert_resource(TimeUpdateStrategy::ManualDuration(
        std::time::Duration::from_millis(50),
    ));
    app.world_mut().entity_mut(e).insert(Interaction::Hovered);
    app.update();
    let transform = |app: &App| *app.world().get::<UiTransform>(e).unwrap();
    assert_eq!(transform(&app).scale, Vec2::ONE);
    assert!((transform(&app).rotation.as_degrees() - 90.).abs() < 0.01);
    app.update();
    assert_eq!(transform(&app).scale, Vec2::ONE);
    assert_eq!(transform(&app).translation.y, Val::Px(10.));
    app.update();
    assert!((transform(&app).scale.x - 1.75).abs() < 0.01);
    app.update();
    assert_eq!(transform(&app).scale, Vec2::splat(2.));
    let tick = |app: &App| {
        app.world()
            .entity(e)
            .get_ref::<UiTransform>()
            .unwrap()
            .last_changed()
    };
    let last = tick(&app);
    app.update();
    assert_eq!(tick(&app), last);
    app.world_mut().entity_mut(e).insert(Interaction::None);
    for _ in 0..5 {
        app.update();
    }
    assert_eq!(transform(&app), UiTransform::IDENTITY);
}

#[test]
fn responsive_grid_uses_native_minmax_and_auto_fit() {
    use bevy::ui::{GridTrackRepetition, MaxTrackSizingFunction, MinTrackSizingFunction};
    let (app, e) = mount(
        "bevy-node",
        json!({
            "display":"grid","gridTemplateColumns":"repeat(auto-fit, minmax(80px, 1fr))",
            "width":"75vmin","height":"60vmax"
        }),
    );
    let node = app.world().get::<Node>(e).unwrap();
    assert_eq!(node.width, Val::VMin(75.));
    assert_eq!(node.height, Val::VMax(60.));
    assert_eq!(
        node.grid_template_columns,
        vec![RepeatedGridTrack::minmax::<RepeatedGridTrack>(
            GridTrackRepetition::AutoFit,
            MinTrackSizingFunction::Px(80.),
            MaxTrackSizingFunction::Fraction(1.)
        )]
    );
}

#[test]
fn nine_slice_image_and_tint_multiply_opacity() {
    use bevy::ui::widget::NodeImageMode;
    let (mut app, client) = setup_app();
    let id = client.create_node(ROOT_ID.into(),"bevy-image".into(),json!({
        "src":"ui/button.png","style":{"imageSlice":8,"tint":"rgba(0, 255, 0, 0.5)","opacity":0.5}
    }).to_string());
    client.append_child(ROOT_ID.into(), 0, id);
    app.update();
    let image = app.world().get::<ImageNode>(node_entity(&app, id)).unwrap();
    let NodeImageMode::Sliced(slicer) = &image.image_mode else {
        panic!("nine slice expected");
    };
    assert_eq!(slicer.border.top, 8.);
    assert_eq!(image.color.to_srgba().green, 1.);
    assert!((image.color.alpha() - 0.25).abs() < 0.001);
}

#[test]
fn text_can_change_before_first_frame() {
    let (mut app, client) = setup_app();
    let id = client.create_node(
        ROOT_ID.into(),
        "bevy-text".into(),
        json!({"content":"old"}).to_string(),
    );
    client.append_child(ROOT_ID.into(), 0, id);
    client.update_node(ROOT_ID.into(),id,json!({"content":"new","style":{"fontSize":18,"textShadow":"2px 2px rgba(255, 0, 0, 0.4)"}}).to_string());
    app.update();
    let label = app.world().entity(node_entity(&app, id));
    assert_eq!(label.get::<Text>().unwrap().0, "new");
    assert_eq!(label.get::<TextFont>().unwrap().font_size, 18.);
    assert!(
        (label
            .get::<bevy::ui::widget::TextShadow>()
            .unwrap()
            .color
            .alpha()
            - 0.4)
            .abs()
            < 0.001
    );
}

#[test]
fn button_background_asset_resets_on_update() {
    use bevy::ui::widget::NodeImageMode;
    let (mut app, client) = setup_app();
    let id = client.create_node(
        ROOT_ID.into(),
        "bevy-button".into(),
        json!({
            "style":{"backgroundImage":"ui/button.png","imageSlice":"8 16","tint":"red"}
        })
        .to_string(),
    );
    client.append_child(ROOT_ID.into(), 0, id);
    app.update();
    let e = node_entity(&app, id);
    let image = app.world().get::<ImageNode>(e).unwrap();
    assert!(matches!(image.image_mode, NodeImageMode::Sliced(_)));
    assert_eq!(image.color.to_srgba().green, 0.);
    client.update_node(ROOT_ID.into(), id, "{}".into());
    app.update();
    assert!(app.world().get::<ImageNode>(e).is_none());
    assert!(app.world().get::<Button>(e).is_some());
}

#[test]
fn ignored_pointer_preserves_base_style() {
    let (mut app, e) = mount(
        "bevy-text",
        json!({"pointerEvents":"none","color":"red","hover":{"color":"blue"}}),
    );
    app.world_mut().entity_mut(e).insert(Interaction::Hovered);
    app.update();
    assert_eq!(
        app.world().get::<TextColor>(e).unwrap().0.to_srgba().red,
        1.
    );
}
