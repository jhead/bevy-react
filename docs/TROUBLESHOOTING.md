# Troubleshooting

## The game window opens without a panel

1. Check that the app adds `DefaultPlugins`, then `js_bevy::JsPlugin` and `ReactPlugin`. Provide a camera and give the root enough space.
2. For development, start Vite on the port used by `ViteDevSource` (default 5173). The examples use `src/main.tsx`. Set it explicitly when starting from the default source.
3. Verify that the entry module default-exports `createBevyApp(<App />)`. If hooks fail, check that Vite deduplicates React and both packages use [compatible versions](BEVY_VERSION.md).
4. For a release, rebuild the renderer and [the UI bundle](BUILD.md) before recompiling the host. Check for imports that require [browser APIs](BOA_COMPAT.md).
5. Review the game logs or inspect `Res<bevy_react::js_bevy::JsRuntimeError>`. A missing asset should also be investigated through Bevy's asset loading logs.

## An error appears in the game

`JsPlugin` displays an overlay in debug builds. Release builds keep the error resource and hide the overlay unless you enable the `error-overlay` Cargo feature. Use a separate game-owned fallback for players.

`JsRuntimeError.last_error` contains the latest reported message, source and optional stack. Sources include script or module errors, failed jobs, unhandled rejections, `console.error` and exceptions reported by React's error boundary. The **Dismiss** button and **Escape** clear the message. Dismissing it does not repair the failing component.

Watch `ReactMountStatus` on each `ReactRoot` to show a game-owned fallback. It starts at `Loading`, becomes `Mounted` when the app accepts a render request, and changes to `Failed(message)` on asset, import, or root render errors. A mounted root can still be waiting for layout. Keep diagnostic messages out of player-facing screens.

For a script retry, replace the failed source and insert `ReactDirtyFlag` on that root. For missing assets, correct the asset and reload it through Bevy's asset server. Inside a React tree, `<BevyErrorBoundary fallback={<Text>Panel unavailable</Text>}>` can replace just the failed subtree.

To test error reporting, temporarily render a component that throws.

```tsx
function FailingPanel(): never {
  throw new Error("Intentional UI failure");
}
```

When a native engine panic causes a context restart, `engine_generation` changes and the plugin schedules a remount. React-local state can be lost. Keep persistent values in game resources.

## A stack trace points at generated JavaScript

The examples enable Vite source maps. When a frame includes a script location, the host checks `sourceMappingURL` and then the corresponding `.map` file. HTTP source maps require the `fetch` feature on native targets. The host caches decoded maps. A function name alone does not contain enough information to recover a source location.

See [source map handling](../plugin/src/js/sourcemap_enrich.rs) and [DevTools](DEVTOOLS.md) for more context.
