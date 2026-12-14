# JavaScript in Boa

The game embeds [Boa](https://github.com/boa-dev/boa). Use portable JavaScript and the native UI components. Code that measures DOM elements, reads stylesheets or imports Node.js built-ins will need a different implementation.

| API | Behavior |
| --- | --- |
| `setTimeout`, `setInterval`, promises | The engine advances queued work on frame ticks and commands. Callback timing depends on the game loop. |
| `requestAnimationFrame` | A timer shim approximates a frame. It has no guarantee of display synchronization. |
| `MessageChannel` | Scheduler shim backed by timers |
| `fetch` | Asynchronous HTTP when the `fetch` feature is enabled |
| `WebSocket` | Native targets with the `websocket` feature |
| `console` | Forwarded to Rust logging. Errors can populate `JsRuntimeError`. |
| Locale formatting | Fallbacks for common date, time and number formatting. Check output if your game depends on localization. |
| `navigator.clipboard` | Unavailable. The text input uses an in-process clipboard. |
| `window` | Alias and minimal development shims only |
| `document` | Unavailable |

Use [the bridge](BRIDGE.md) to access game services. Test third-party packages in a [built bundle](BUILD.md), including module initialization. A TypeScript or Vite build can succeed even when a package assumes browser globals at runtime.

The [job executor](../plugin/src/js/jobs.rs) advances pending asynchronous jobs on native and WASM targets. A single long-running JavaScript callback can still delay other work. Keep handlers short, and avoid treating the runtime as an isolation boundary for untrusted code.
