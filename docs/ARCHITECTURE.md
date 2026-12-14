# How a React update reaches Bevy

React runs in Boa. Bevy owns the UI entities, layout, picking and drawing. A React host instance identifies an entity by its node ID and root ID. The TypeScript renderer never mutates the world directly.

```text
React component
    │  reconciliation
    ▼
Host mutations ────► ReactClient ────► Bevy UI entities
                                           │
React handlers ◄──── ReactEventQueue ◄─────┘ input

React hooks ◄─────── ReactBridge ◄───────── ECS snapshots
callNative ─────────► ReactBridge ────────► game commands
```

## Mount and unmount

1. [JsPlugin](../plugin/src/js_bevy/plugin.rs) starts the engine and registers extensions. On native platforms Boa runs on a worker thread. On WASM the host pumps pending jobs during updates.
2. [ReactPlugin](../plugin/src/react/plugin.rs) installs the bridge, render and input systems. A root has a `ReactRoot` identity, a Bevy `Node` and a `ReactContext` for node mappings.
3. A dirty root loads its module and calls `default.render(rootId)`. [createBevyApp](../packages/bevy-react/src/index.ts) provides the default export. Each [root](../packages/bevy-react/src/roots.ts) has its own fiber container and instance map.
4. When the game removes the root, [teardown](../plugin/src/react/systems/teardown.rs) releases entity mappings, clears focus and asks React to unmount so effects can clean up.

Use a distinct module name for each independent bundle. Root IDs distinguish mounted trees. Module names identify cached JavaScript. State channels and command names are shared across bundles in one runtime.

## Apply a commit

The [reconciler](../packages/bevy-react/src/reconciler.ts) creates, updates, inserts and removes host instances. A create operation includes the element type and serialized props. When `binary_ops` is enabled, the renderer can group operations into a [BRRP frame](PROTO.md). Both paths feed [ReactClient](../plugin/src/react/client.rs).

[process_react_messages](../plugin/src/react/systems/render.rs) takes the queued operations for a frame, resolves IDs through `ReactContext`, and issues Bevy commands. Newly arriving work waits for a later drain. Deferred commands complete before systems use the resulting tree. A root clear must preserve nodes created for an incoming tree that have yet to attach.

[Styles](STYLE_PROPS.md) become a Bevy `Node` and related visual components. Bevy applies interaction states such as hover and focus without asking React for a new render. A [bundle registry](ECS_ESCAPE.md) can attach additional game components by name.

## Send input and state

[Input systems](../plugin/src/react/systems/input.rs) collect pointer, keyboard and focus changes. `ReactEventQueue` batches structured events for JavaScript. [Event dispatch](../packages/bevy-react/src/events.ts) looks up the target root and node. Event handlers may update React state and start another commit.

The [data bridge](BRIDGE.md) carries named game snapshots and commands separately. Rust snapshots changed resources and registered queries. React hooks read the most recent value. Commands run with exclusive world access and resolve asynchronously in JavaScript. Keep expensive work outside command handlers.

## Loading and failures

- `ViteDevSource::into_bundle` opts a root into Vite reloads. Reloading evicts cached application modules and keeps the Vite client connected.
- [Release builds](BUILD.md) can embed JavaScript, use Bevy assets or load a file on native targets.
- Native context recovery recreates JavaScript state. Keep durable game state in Bevy and restore the UI from snapshots.
- `ReactMountStatus` tracks startup and failures on each root. [JsRuntimeError](TROUBLESHOOTING.md) exposes the latest reported error. [DevTools](DEVTOOLS.md) can inspect the tree and entity map during development.

Read [Boa compatibility](BOA_COMPAT.md) before bringing in packages that rely on the browser or Node.js.
