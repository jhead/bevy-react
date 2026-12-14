# Share game state with React

Use `ReactBridge` to read game state in React and request actions from Bevy. State moves through named JSON channels. Commands run in Rust with exclusive access to the Bevy world and return a promise to JavaScript.

| Goal | Rust | TypeScript |
| --- | --- | --- |
| Mirror a Bevy resource | `register_resource_store` | `useResource` |
| Mirror a collection of entities | `register_query_store` | `useQuery` |
| Publish a calculated value | `publish` | `useBridgeState` |
| Handle an action | `register` or `register_typed` | `callNative` |

See the [HUD example](../examples/hud/) for a complete game and UI pair.

## Resource store and command

Install `JsPlugin` and `ReactPlugin` as in [Getting started](GETTING_STARTED.md). Add `serde` with the `derive` feature and `serde_json` to your game's dependencies. Initialize the resource with `.init_resource::<PlayerStats>()` and register the startup system with `.add_systems(Startup, setup_bridge)`.

```rust
use bevy::prelude::*;
use bevy_react::ReactBridge;
use serde::Serialize;
use serde_json::json;

#[derive(Resource, Clone, Default, Serialize)]
struct PlayerStats {
    score: u32,
}

fn setup_bridge(bridge: Res<ReactBridge>) {
    bridge.register_resource_store::<PlayerStats>("hud");
    bridge.register("add_score", |world, args| {
        let Some(points) = args.as_u64().and_then(|v| u32::try_from(v).ok()) else {
            return json!({ "error": "expected a nonnegative integer in range" });
        };
        let mut stats = world.resource_mut::<PlayerStats>();
        stats.score = stats.score.saturating_add(points);
        json!({ "score": stats.score })
    });
}
```

The plugin snapshots added or changed resources during a frame update. The hook below reads the latest snapshot for `hud` and uses `initial` until one is available. A later mount receives the current snapshot even if the game published it before the UI loaded.

```tsx
import { Button, Text, callNative, createBevyApp, useResource } from "bevy-react";

type Stats = { score: number };
const initial: Stats = { score: 0 };

function ScoreButton() {
  const score = useResource("hud", initial, stats => stats.score);

  async function addPoints() {
    try {
      await callNative<Stats>("add_score", 10, { timeoutMs: 5000 });
    } catch (error) {
      console.error("Could not update the score", error);
    }
  }

  return (
    <Button onClick={addPoints} style={{ padding: 12, backgroundColor: "#244363" }}>
      <Text>Score: {score}</Text>
    </Button>
  );
}

export default createBevyApp(<ScoreButton />);
```

All roots in a runtime share channel and command names. Choose names deliberately. Keep gameplay rules in Rust and validate arguments in the handler. TypeScript annotations describe expected JSON shapes without enforcing them at runtime.

### Command lifetime

- `process_react_bridge_calls` runs queued handlers with `&mut World`. Keep them short so they do not delay the frame.
- The next bridge flush delivers each result by request ID. An object with exactly one string field named `error` rejects the promise. An unknown command produces that error shape.
- The default timeout is 30 seconds. Use a positive, finite `timeoutMs` to override it. Unmounting the last root in a bundle rejects that bundle's pending calls.
- A timeout or unmount can discard a result after Rust has executed the command. Before retrying actions with side effects, check game state or use a request identifier to avoid duplicates.

## Manual snapshots and selectors

Use `bridge.publish("fps", fps)` in a system for an ad hoc serializable value. The next flush delivers the most recent value for the channel. Multiple publishes to one channel within the same flush coalesce, so use a separate event stream when every intermediate value matters.

```tsx
const fps = useBridgeState<number>("fps", 0);
const score = useBridgeState("hud", initial, stats => stats.score);
```

`useBridgeState`, `useResource` and `useQuery` all accept an optional selector. The hook compares selected values with `Object.is`. Select a scalar or stable reference to avoid unnecessary rerenders. Outside a component, read with `getBridgeState(channel)` or call `subscribeBridge(channel, listener)`. The latter returns an unsubscribe function.

## Query stores

Register a snapshot function at startup. For large worlds, mark the store dirty when the relevant components change. Schedule the watcher in `Update` and include entity removals.

```rust
use bevy::prelude::*;
use bevy_react::ReactBridge;
use serde_json::json;

#[derive(Component)]
struct Enemy {
    hp: i32,
}

fn register_enemies(bridge: Res<ReactBridge>) {
    bridge.register_query_store("enemies", |world| {
        let mut query = world.query::<(Entity, &Enemy)>();
        let rows: Vec<_> = query.iter(world).map(|(entity, enemy)| {
            json!({ "id": entity.to_bits().to_string(), "hp": enemy.hp })
        }).collect();
        json!(rows)
    });
}

fn watch_enemies(
    bridge: Res<ReactBridge>,
    changed: Query<(), Changed<Enemy>>,
    mut removed: RemovedComponents<Enemy>,
) {
    let had_removals = removed.read().count() > 0;
    if !changed.is_empty() || had_removals {
        bridge.mark_query_dirty("enemies");
    }
}
```

```tsx
type EnemyRow = { id: string; hp: number };
const enemies = useQuery<EnemyRow[]>("enemies", []);
```

The first flush takes an initial snapshot. A dirty query only publishes when the JSON changes. For cheap queries, `register_query_store_each_frame` runs the snapshot function on every flush. Use `unregister_query_store` or `unregister_resource_store` when a store is no longer needed.

## Generate TypeScript bindings

Enable `bridge-codegen` on `bevy_react` and add `ts-rs` to the game crate. The [HUD definitions](../examples/hud/src/bridge_types.rs) show how to generate bindings without launching the game.

1. Derive `Serialize` and `ts_rs::TS` on your resource.
2. Pair each handler with `BridgeCommandMeta` in a `BridgeCommandSet`. The metadata lists the Rust command name, TypeScript function name, argument type and result type. The type strings are supplied by the author.
3. Register the set with `.apply(&bridge)`. Pass the same set to `GeneratedBridgeTs::with_command_set` and the resource to `with_type` when generating bindings.
4. Use `assert_bridge_typescript_fresh` in a Rust test to compare generated files with the committed versions. The environment variable `UPDATE_BRIDGE_TYPES=1` makes the test rewrite them.

From this repository's root, regenerate the [shared TypeScript package](../packages/bridge-types/src/) and run its freshness test.

```sh
./scripts/generate-bridge-types.sh
cargo test --locked -p hud bridge_types::tests::generated_bridge_typescript_is_fresh -- --exact
```

The HUD consumes the generated functions directly.

```ts
import { addScore, heal, type PlayerStats } from "bridge-types";
```

For a separate application, choose a directory in your own TypeScript package. Check in the generated files and run the freshness test in CI.
