# Main menu

Try **Play**, **Options** and **Credits**, then return with **Back**. [App.tsx](ui/src/App.tsx) uses React state for navigation and `useInteraction` for hover and press feedback.

![Main menu](../../docs/media/menu.png)

## Run from the repository root

```sh
pnpm install --frozen-lockfile --ignore-scripts
pnpm --filter bevy-react build
pnpm --dir examples/menu/ui dev
```

In another terminal, run `cargo run -p menu`. To use an embedded UI instead, stop Vite and build the [release version](../../docs/BUILD.md).

```sh
pnpm --dir examples/menu/ui build
cargo run --release -p menu
```

See [the Rust host](src/main.rs) and [style reference](../../docs/STYLE_PROPS.md).
