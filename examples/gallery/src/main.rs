use bevy::prelude::*;
use bevy_react::{ReactBundle, ReactHmrRoot, ReactPlugin, js_bevy::JsPlugin};

#[path = "../../common/auto_screenshot.rs"]
mod auto_screenshot;

fn main() {
    App::new()
        .add_plugins(DefaultPlugins)
        .add_plugins(JsPlugin)
        .add_plugins(ReactPlugin)
        .add_plugins(auto_screenshot::AutoScreenshotPlugin)
        .add_systems(Startup, setup)
        .run();
}

fn setup(mut commands: Commands) {
    commands.spawn(Camera2d);

    #[cfg(debug_assertions)]
    let js_source = bevy_react::ViteDevSource::default()
        .with_module_name("bevy-react-gallery-vite")
        .with_entry_point("src/main.tsx")
        .into();
    #[cfg(not(debug_assertions))]
    let js_source = bevy_react::ReactScriptSource::from_embedded(
        "bevy-react-gallery",
        include_str!("../ui/dist/app.js"),
    );

    commands.spawn((
        ReactBundle::new(
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                position_type: PositionType::Absolute,
                ..default()
            },
            js_source,
        ),
        ReactHmrRoot,
    ));
}
