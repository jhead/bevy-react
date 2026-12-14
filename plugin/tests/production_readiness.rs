//! Full production ESM → React → Boa → Bevy checks. Run scripts/demo-smoke.sh
//! to build the fixtures first. Synthetic clicks bypass window picking.
#![cfg(all(feature = "binary_ops", not(target_arch = "wasm32")))]

use bevy::prelude::*;
use bevy_react::js::{JsEngineBuilder, JsEngineClient};
use bevy_react::*;
use serde_json::json;
use std::time::{Duration, Instant};

struct Fixture {
    app: App,
    js: JsEngineClient,
    events: ReactEventQueue,
    bridge: ReactBridge,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.js.shutdown();
    }
}

impl Fixture {
    fn new(binary: bool) -> Self {
        let (client, receiver) = ReactClient::new();
        let events = ReactEventQueue::new();
        let bridge = ReactBridge::new();
        let entities = ReactEntityMap::default();
        let js = JsEngineBuilder::new()
            .with_extension(ReactJsExtension::new(
                client,
                events.clone(),
                bridge.clone(),
                ReactReloadFlag::new(),
                entities.clone(),
            ))
            .build()
            .unwrap()
            .start()
            .unwrap();
        js.execute(format!("globalThis.__BEVY_REACT_BINARY_OPS = {binary};"));
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>()
            .init_asset::<Font>()
            .init_resource::<ReactRootMap>()
            .insert_resource(entities)
            .insert_resource(ReactMessageReceiver(receiver))
            .add_systems(Update, process_react_messages);
        Self {
            app,
            js,
            events,
            bridge,
        }
    }

    fn mount(&mut self, name: &str) {
        let world = self.app.world_mut();
        let entity = world
            .spawn((ReactRoot { id: name.into() }, Node::default()))
            .id();
        world.entity_mut(entity).insert(ReactContext {
            root: Some(entity),
            ..default()
        });
        world
            .resource_mut::<ReactRootMap>()
            .roots
            .insert(name.into(), entity);
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../examples/{name}/ui/dist/app.js"));
        let source = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("Build {} first: {e}", path.display()));
        self.js.load_esm_module(name, source);
        self.js.execute(format!("import('{name}').then(m => m.default.render('{name}')).catch(e=>console.error(String(e)))"));
    }

    fn expect_text(&mut self, root_id: &str, label: &str) -> Entity {
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            self.js.flush_event_loop();
            self.app.update();
            if let Some(err) = self.js.error_reporter().take() {
                panic!("Boa failed: {err:?}");
            }
            let world = self.app.world();
            let root = world.resource::<ReactRootMap>().roots[root_id];
            let nodes = &world.get::<ReactContext>(root).unwrap().nodes;
            for (&id, &e) in nodes {
                assert_eq!(
                    world.resource::<ReactEntityMap>().get(id),
                    Some(e.to_bits()),
                    "duplicate or stale ID for {root_id}"
                );
                if world.get::<Text>(e).is_some_and(|t| t.0 == label)
                    && world.get::<ChildOf>(e).is_some()
                {
                    assert!(
                        world.get::<TextLayout>(e).is_some(),
                        "missing layout on {label}"
                    );
                    return e;
                }
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for {label:?} in {root_id}"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn increment(&mut self, count: u32) {
        let label = self.expect_text("demo", "Increment");
        let world = self.app.world();
        let button = world.get::<ChildOf>(label).unwrap().parent();
        assert!(world.get::<Button>(button).is_some());
        self.events.push_event(
            "demo",
            world.get::<ReactNode>(button).unwrap().node_id,
            "click",
            json!({}),
        );
        self.js.execute(FLUSH_EVENTS_SCRIPT);
        self.expect_text("demo", &count.to_string());
    }

    fn publish_score(&self, score: u32) {
        self.bridge
            .publish("hud", json!({"hp":23,"max_hp":100,"score":score}));
        self.js.execute("__react_flush_bridge()");
    }
}

fn multi_root(binary: bool) {
    let mut fixture = Fixture::new(binary);
    fixture.mount("demo");
    fixture.increment(1);
    fixture.mount("hud");
    fixture.expect_text("hud", "Score 0");
    fixture.increment(2);
    fixture.publish_score(73);
    fixture.expect_text("hud", "Score 73");
    fixture.increment(3);
}

fn late_mount(binary: bool) {
    let mut fixture = Fixture::new(binary);
    fixture.publish_score(42);
    fixture.mount("hud");
    fixture.expect_text("hud", "Score 42");
    fixture.publish_score(43);
    fixture.expect_text("hud", "Score 43");
}

#[test]
#[ignore = "requires built demo and HUD bundles"]
fn independent_bundles_enum() {
    multi_root(false)
}
#[test]
#[ignore = "requires built demo and HUD bundles"]
fn independent_bundles_binary() {
    multi_root(true)
}
#[test]
#[ignore = "requires built HUD bundle"]
fn late_mount_enum() {
    late_mount(false)
}
#[test]
#[ignore = "requires built HUD bundle"]
fn late_mount_binary() {
    late_mount(true)
}
