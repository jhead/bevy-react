# ECS escape hatch

React UI nodes are Bevy entities. This escape hatch lets you attach gameplay
components by name and resolve entity handles from TypeScript.

## Attach named bundles

Register callbacks on `BundleRegistry`, then pass their names via the `components` prop.

```rust
use bevy::prelude::*;
use bevy_react::{BundleRegistry, ReactPlugin, js_bevy::JsPlugin};

#[derive(Component)]
struct Glow;

#[derive(Component)]
struct SoundOnHover;

fn main() {
    App::new()
        .add_plugins(DefaultPlugins)
        .add_plugins((JsPlugin, ReactPlugin))
        .add_systems(Startup, register_bundles)
        .run();
}

fn register_bundles(registry: Res<BundleRegistry>) {
    registry
        .register("Glow", |entity, world| {
            world.entity_mut(entity).insert(Glow);
        })
        .register_with_remove(
            "SoundOnHover",
            |entity, world| {
                world.entity_mut(entity).insert(SoundOnHover);
            },
            |entity, world| {
                world.entity_mut(entity).remove::<SoundOnHover>();
            },
        );
}
```

```tsx
import { Node, useEntityRef } from "bevy-react";

function HudPip() {
  const [ref, entity] = useEntityRef();

  return (
    <Node
      ref={ref}
      components={["Glow", "SoundOnHover"]}
      onClick={() => console.log("Entity", entity?.bits)}
      style={{ width: 32, height: 32, backgroundColor: "#4ade80" }}
    />
  );
}
```

Desired names are stored on the entity as `ReactBundleNames`. The
`apply_react_bundles` system diffs against previously applied names and runs
registry apply / remove callbacks.

## Resolve entity handles

`useEntityRef()` returns a React ref and the corresponding entity handle. The handle is initially `null` because Bevy processes creation on a later update. To look up a known node ID, use `resolveEntity(nodeId)` or call the `useEntity(nodeId)` hook from a component.

Treat these handles as temporary. On the Rust side, check that the entity still exists and has the expected components before using it. Avoid persisting entity bits across sessions. JavaScript numbers also have limited integer precision. Use stable game IDs for durable references.

## Removing components

Unknown bundle names produce a warning. Use `register_with_remove` when removing a name from the `components` prop should also remove its components. Keep cleanup for resources outside the entity separate from that callback so a root despawn can also release them.
