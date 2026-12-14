# Component gallery

Browse the button, text, input, slider, checkbox and layout samples in [App.tsx](ui/src/App.tsx). The inspectors are optional.

![Native component gallery](../../docs/media/gallery.png)

## Run from the repository root

```sh
pnpm install --frozen-lockfile --ignore-scripts
pnpm --filter bevy-react build
pnpm --dir examples/gallery/ui dev
```

In another terminal, run `cargo run -p gallery`. To use an embedded UI instead, stop Vite and build the [release version](../../docs/BUILD.md).

```sh
pnpm --dir examples/gallery/ui build
cargo run --release -p gallery
```

For the WebSocket inspector on `127.0.0.1:8098`, run `cargo run -p gallery --features devtools`. For the egui entity inspector, run `cargo run -p gallery --features egui` while Vite is running. See [the Rust host](src/main.rs) and [DevTools](../../docs/DEVTOOLS.md).
