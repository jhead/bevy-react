# bevy-react

Write native Bevy UI in React. Bundle this renderer with React 19.1+ and use the matching [Rust plugin](https://github.com/jhead/bevy-react/tree/main/plugin) to run the module in Boa.

```tsx
import { Text, createBevyApp, useResource } from "bevy-react";

function Hud() {
  const score = useResource<number>("score", 0);
  return <Text style={{ fontSize: 24 }}>Score: {score}</Text>;
}

export default createBevyApp(<Hud />);
```

[Getting started](https://github.com/jhead/bevy-react/blob/main/docs/GETTING_STARTED.md) · [Styles](https://github.com/jhead/bevy-react/blob/main/docs/STYLE_PROPS.md) · [Examples](https://github.com/jhead/bevy-react/tree/main/examples)
