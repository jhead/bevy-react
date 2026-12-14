//! Run with the demo's Vite server listening on BEVY_REACT_VITE_URL.
#![cfg(all(
    feature = "websocket",
    feature = "fetch",
    not(target_arch = "wasm32"),
    not(feature = "devtools"),
    not(feature = "egui")
))]
use bevy::{picking::hover::HoverMap, prelude::*};
use bevy_react::{
    ReactPlugin, ViteDevSource,
    js_bevy::{JsClientResource, JsPlugin, JsRuntimeError},
};
use std::time::{Duration, Instant};

#[test]
#[ignore = "requires demo Vite dev server"]
fn demo_mounts_and_reloads_in_boa() {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin::default(),
        bevy::input::InputPlugin,
    ))
    .init_resource::<HoverMap>()
    .init_asset::<Image>()
    .init_asset::<Font>()
    .add_plugins((JsPlugin, ReactPlugin));
    let url = std::env::var("BEVY_REACT_VITE_URL").expect("demo URL");
    app.world_mut().spawn(
        ViteDevSource::default()
            .with_dev_server_url(url)
            .with_entry_point("src/main.tsx")
            .into_bundle(Node::default()),
    );
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut initial = None;
    let mut reloads = 0;
    loop {
        app.update();
        if let Some(err) = &app.world().resource::<JsRuntimeError>().last_error {
            panic!("Vite startup error: {err:?}");
        }
        let world = app.world_mut();
        if let Some((entity, _)) = world
            .query::<(Entity, &Text)>()
            .iter(world)
            .find(|(_, text)| text.0 == "Increment")
        {
            if let Some(previous) = initial {
                if previous != entity && world.get_entity(previous).is_err() {
                    reloads += 1;
                    if reloads == 2 {
                        break;
                    }
                    initial = Some(entity);
                    println!("Demo mounted");
                }
            } else {
                initial = Some(entity);
                println!("Demo mounted");
            }
        }
        assert!(
            Instant::now() < deadline,
            "Demo did not mount or reload, generation {}",
            world.resource::<bevy_react::ReactReloadFlag>().generation()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    app.world().resource::<JsClientResource>().shutdown();
}
