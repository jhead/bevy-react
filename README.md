# bevy-react

Build Bevy menus, HUDs and forms in React. Your components render as native Bevy UI entities. The game handles layout, drawing and input. React runs in [Boa](https://github.com/boa-dev/boa), so you can ship the UI without a browser.

| [Main menu](examples/menu/) | [Settings form](examples/forms/) |
| --- | --- |
| [![Menu with navigation buttons](docs/media/menu.png)](examples/menu/) | [![Settings with text input, checkbox and slider](docs/media/forms.png)](examples/forms/) |

## Run the demo

Install Rust 1.90+, Node.js 22.12+ and pnpm 10. On Linux, install [Bevy’s system dependencies](https://github.com/bevyengine/bevy/blob/v0.17.3/docs/linux_dependencies.md) too.

From the repository root, start the UI in one terminal.

```sh
pnpm install --frozen-lockfile --ignore-scripts
pnpm --filter bevy-react build
pnpm --dir examples/demo/ui dev
```

In a second terminal, run the game.

```sh
cargo run -p demo
```

Click **Increment** in the Bevy window. Edit [App.tsx](examples/demo/ui/src/App.tsx) and save to see Vite reload the UI.

## Write a component

This complete entry module works in [the demo](examples/demo/ui/src/main.tsx).

```tsx
import { useState } from "react";
import { Button, Text, createBevyApp } from "bevy-react";

function Counter() {
  const [score, setScore] = useState(0);

  return (
    <Button
      style={{
        padding: 16,
        backgroundColor: "#244363",
        hover: { backgroundColor: "#346494" },
      }}
      onClick={() => setScore(s => s + 1)}
    >
      <Text>Score: {score}</Text>
    </Button>
  );
}

export default createBevyApp(<Counter />);
```

For game-owned state, see the [HUD demo](examples/hud/). It reads Bevy resources with `useResource` and calls Rust commands from buttons. Browse more controls in the [component gallery](examples/gallery/).

## Use it in your game

Use the Rust crate and TypeScript package from the same checkout. Both are pre-release and unpublished. The current targets are Bevy 0.17.3 and React 19 (19.1 or newer). WASM support is experimental.

[Getting started](docs/GETTING_STARTED.md) · [Examples](docs/EXAMPLES.md) · [Styles](docs/STYLE_PROPS.md) · [Data bridge](docs/BRIDGE.md) · [Release builds](docs/BUILD.md) · [Testing](docs/TESTING.md)

Run `cargo doc -p bevy_react --no-deps --open` for the Rust API. [Contributions](CONTRIBUTING.md) welcome. [MIT license](LICENSE).
