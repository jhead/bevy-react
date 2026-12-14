# Inspect a React UI

Use the [gallery](../examples/gallery/) for local development. Its Bevy host enables the `devtools` feature, which opens a JSON WebSocket on `127.0.0.1:8098`. Snapshots may contain UI data. Keep the inspector disabled in player builds.

| Feature | Inspector |
| --- | --- |
| `devtools` | Local WebSocket with React and Bevy snapshots |
| `egui` | In-game **React Nodes** panel listing node IDs and entities |
| `devtools-full` | Both |

These are opt-in Cargo features. `ReactPlugin` installs the selected inspectors. To display the panel, start the gallery UI as in [Examples](EXAMPLES.md), then run `cargo run -p gallery --features egui`.

## Request a snapshot

While the gallery is running, use a WebSocket client or run the following in a Node.js session with WebSocket support.

```js
const ws = new WebSocket("ws://127.0.0.1:8098");
ws.onmessage = event => console.log(JSON.parse(event.data));
ws.onopen = () => ws.send(JSON.stringify({ type: "request_dump" }));
```

The TypeScript package connects automatically when the host signals that DevTools is enabled and WebSocket is available. The server can return these messages.

| `type` | Contents |
| --- | --- |
| `hello` | Protocol banner |
| `ecs_map` | Per-root mapping from React node ID to Bevy entity |
| `tree` | Host instance tree |
| `fiber_tree` | React fiber snapshot |

The server accepts `request_dump` and `ping` requests. For direct inspection from JavaScript running in the UI, call `__bevyReactDevTools.dump()` or `__bevyReactDevTools.dumpFibers()`.

## Protocol limits

The bridge also supports `{ event, payload }` envelopes for `backendVersion`, `bridgeProtocol`, `rendererAttached` and `operations`. Here `operations` contains a JSON fiber snapshot. Standalone React DevTools expects its own backend and a binary operations protocol. Use a custom client for these snapshots.
