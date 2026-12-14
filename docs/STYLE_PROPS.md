# Style props

Pass a typed [`BevyStyle`](../packages/bevy-react/src/types.ts) object to `style`. These inline properties map to native Bevy UI components. A browser stylesheet, selector engine and DOM are unnecessary.

```tsx
import { Button, Node, Text } from "bevy-react"

export function Menu({ onPlay }: { onPlay: () => void }) {
  return (
    <Node style={{ color: "white", fontSize: 18, padding: 16 }}>
      <Button
        onClick={onPlay}
        style={{
          padding: "10px 20px",
          backgroundColor: "#203246",
          borderRadius: 8,
          hover: { scale: 1.05, backgroundColor: "#365a86" },
          pressed: { scale: 0.98, translateY: 2 },
          transition: "backgroundColor 150ms, scale 100ms ease-out",
        }}
      >
        <Text style={{ textShadow: "1px 2px rgba(0, 0, 0, 0.5)" }}>
          Play
        </Text>
      </Button>
    </Node>
  )
}
```

## Themes and responsive layouts

Call `createTheme` once at module scope. TypeScript infers the theme shape from the defaults. Each `useTheme()` reads the complete value from the closest provider or returns the defaults when no provider is present. Spread the defaults to override individual fields.

```tsx
import { createTheme, Text, useViewport } from "bevy-react"

const defaults = { accent: "white", fontSize: 20 }
const { Provider, useTheme } = createTheme(defaults)

function Score({ points }: { points: number }) {
  const theme = useTheme()
  const viewport = useViewport()
  const compact = viewport !== null && viewport.width < 640
  return (
    <Text style={{ color: theme.accent, fontSize: theme.fontSize }}>
      {compact ? String(points) : `Score ${points}`}
    </Text>
  )
}

export function Hud() {
  return (
    <Provider value={{ ...defaults, accent: "#ffd166" }}>
      <Score points={1200} />
    </Provider>
  )
}
```

`useViewport()` subscribes to the built-in `bevy-react:viewport` bridge channel. It returns `null` until a primary window size is available. The `Viewport` snapshot contains `width` and `height` in logical pixels, plus `scaleFactor` for conversion to physical pixels. Use the logical size directly for breakpoints. Prefer flex, grid, or percentage lengths when only spacing or sizing needs to adapt.

## Value types

| Kind | Accepted forms |
|---|---|
| Length (`width`, `margin`, …) | number (treated as `px`), `"100px"`, `"50%"`, `"auto"`, `"10vw"`, `"20vh"`, `"5vmin"`, `"5vmax"` |
| Scalar (`aspectRatio`, `lineHeight`, `opacity`) | number (no implied `px`), or string (`"16/9"`, `"1.5"`, `"50%"`) |
| Color | named (CSS Level 1–3 table), `#RGB` / `#RGBA` / `#RRGGBB` / `#RRGGBBAA`, `rgb`/`rgba` (legacy commas or modern space/`/` syntax), `hsl`/`hsla` |
| Enums | string keywords as listed per property |

Use one to four lengths for `margin`, `padding`, `borderWidth`, `borderRadius`, and `imageSlice`. Per-side and per-corner properties override these shorthands. `gap` takes one or two lengths.

## Layout props → Bevy `Node`

Layout applies to all host elements, including `Text` and `Image`. For a grid that adapts to available width, use `display: "grid"` with `gridTemplateColumns: "repeat(auto-fit, minmax(80px, 1fr))"`.

| Prop (camelCase) | Notes / accepted values |
|---|---|
| `width`, `height` | Length |
| `minWidth`, `minHeight` | Length |
| `maxWidth`, `maxHeight` | Length |
| `aspectRatio` | number or `"16/9"` → `Node::aspect_ratio` |
| `flexDirection` | `row`, `column`, `row-reverse` / `rowReverse`, `column-reverse` / `columnReverse` |
| `flexWrap` | `nowrap` / `noWrap` / `no-wrap`, `wrap`, `wrap-reverse` / `wrapReverse` |
| `flexGrow`, `flexShrink` | number |
| `flexBasis` | Length |
| `alignItems` | `start` / `flex-start`, `end` / `flex-end`, `center`, `baseline`, `stretch` |
| `alignSelf` | `auto`, plus same as `alignItems` |
| `alignContent` | `start` / `flex-start`, `end` / `flex-end`, `center`, `stretch`, `space-between` / `spaceBetween`, `space-around` / `spaceAround`, `space-evenly` / `spaceEvenly` |
| `justifyContent` | `start` / `flex-start`, `end` / `flex-end`, `center`, `space-between` / `spaceBetween`, `space-around` / `spaceAround`, `space-evenly` / `spaceEvenly` |
| `justifyItems` | `start` / `flex-start`, `end` / `flex-end`, `center`, `baseline`, `stretch` |
| `justifySelf` | `auto`, plus same as `justifyItems` |
| `gridTemplateColumns`, `gridTemplateRows` | Tracks include `1fr`, `100px`, `auto`, `min-content`, `max-content`, `%`, `fit-content(…)`, `minmax(80px, 1fr)`, `repeat(N, tracks)`, `repeat(auto-fill, 120px)`, `repeat(auto-fit, 120px)` |
| `gridAutoColumns`, `gridAutoRows` | Space-separated track sizes |
| `gridAutoFlow` | `row`, `column`, `row dense`, `column dense` |
| `gridColumn`, `gridRow` | Examples include `"1"`, `"1 / 3"`, `"span 2"`, `"1 / span 2"` |
| `gridColumnStart/End`, `gridRowStart/End` | Line indexes, used when the corresponding shorthand is omitted |
| `margin` | 1–4 value shorthand → `UiRect` |
| `marginTop`, `marginRight`, `marginBottom`, `marginLeft` | Length (override shorthand) |
| `padding` | 1–4 value shorthand → `UiRect` |
| `paddingTop`, `paddingRight`, `paddingBottom`, `paddingLeft` | Length |
| `position` | `relative`, `absolute` |
| `top`, `right`, `bottom`, `left` | Length |
| `border` / `borderWidth` | 1–4 value shorthand → border width |
| `borderTop`, `borderRight`, `borderBottom`, `borderLeft` | Length (override shorthand) |
| `gap` | 1 value (both axes) or 2 values (`row column`) |
| `rowGap`, `columnGap` | Length |
| `display` | `flex`, `none`, `grid`, `block` |
| `overflow` | `visible`, `clip` / `hidden`, `scroll` (both axes) |
| `overflowX`, `overflowY` | Per-axis overflow (override shorthand) |
| `overflowClipMargin` | `content-box` / `padding-box` / `border-box`, optional `px` margin (`"content-box 4px"`), or bare length |

## Appearance and transforms

| Prop | Behavior |
|---|---|
| `backgroundColor` | Fill color. Omitting it keeps the node transparent |
| `borderColor` | Color on all four sides |
| `borderTopColor`, `borderRightColor`, `borderBottomColor`, `borderLeftColor` | Per-side overrides |
| `borderRadius` | One to four lengths starting at the top left, clockwise |
| `borderTopLeftRadius`, `borderTopRightRadius`, `borderBottomRightRadius`, `borderBottomLeftRadius` | Per-corner overrides |
| `zIndex` | Local Bevy `ZIndex` |
| `pointerEvents` | `"none"` sets `Pickable::IGNORE` and `FocusPolicy::Pass` on this node. `"auto"` restores blocking |
| `opacity` | A number from 0 to 1 or a percentage. Multiplies the alpha of colors, images, gradients, shadows and React descendants |
| `boxShadow` | Offset X, offset Y, optional blur and spread, then color. Separate multiple layers with commas |
| `backgroundImage`, `backgroundGradient` | A linear gradient, such as `"linear-gradient(to right, #123, rgba(30, 60, 90, 0.4))"`. On a panel or button, `backgroundImage` can also be an asset path like `"ui/button.png"`. These images stretch by default and accept `imageSlice` and `tint` |
| `scale` | Uniform factor, default 1 |
| `rotate` | Clockwise angle in degrees, or a string ending in `deg`, `rad`, or `turn` |
| `translateX`, `translateY` | Offsets after layout. Percentages refer to the node's own width and height |

Bevy transforms use the center of the node. Opacity is applied per drawable, so overlapping child shapes can look different from a browser's composited group.

## Text and images

`color`, `fontSize`, `fontFamily`, `lineHeight`, `lineBreak`, and `textAlign` pass from React containers to descendants. A child overrides only the properties it sets.

| Prop | Behavior |
|---|---|
| `color` | Glyph color, default white |
| `fontSize` | Size in logical pixels |
| `fontFamily` | Path to a font asset, e.g. `"fonts/Inter-Bold.ttf"` |
| `textAlign` | `left`, `start`, `right`, `end`, `center`, or `justify` |
| `lineHeight` | Unitless multiplier, percentage, or length in pixels |
| `lineBreak` | `word`, `character`, `word-or-character`, or `nowrap` |
| `textShadow` | On `Text`, one offset pair in pixels and a color. A third blur length is ignored |
| `objectFit` | `fill` and `stretch` use Bevy `Stretch`. Other options including `cover` and `contain` use Bevy `Auto` |
| `imageSlice` | Nine-slice insets in pixels. Takes precedence over `objectFit` |
| `tint`, `tintColor` | Image color multiplier |

For a resizable image with fixed corners, use `<Image src="ui/frame.png" style={{ width: 240, height: 80, imageSlice: 12 }} />`. Supply a source asset with enough space for both opposing insets.

Use `ReactRootFont(handle)` on a root or `ReactDefaultFontPlugin::new("fonts/Inter.ttf")` for an application default. Explicit and inherited font paths take priority, followed by the root font, then the plugin default. Generic family names such as `sans-serif` are ignored. Supply fonts that contain all the glyphs the game needs. Bevy's optional built-in font only covers a subset.

## Interaction styles

Rust resolves these states without scheduling a React render. JavaScript still owns callbacks such as `onClick`. When multiple states match, each row overrides properties from earlier rows.

| Order | Prop | When active |
|---|---|---|
| 1 | Base properties | Always |
| 2 | `checked` | Bevy UI `Checked` marker |
| 3 | `focused` | Current React keyboard focus |
| 4 | `hover` | Bevy `Interaction` hovered or pressed, or picking `Hovered` |
| 5 | `pressed` | Bevy `Interaction::Pressed` |

Use `transition` on the base style for interaction changes. The supported tracks are `backgroundColor`, `borderColor`, `color`, `tint`, `opacity`, `scale`, `rotate`, `translateX`, and `translateY`. Use `all` as a fallback duration. Other changes take effect immediately.

- An object such as `{ scale: 100, opacity: 150 }` sets durations in milliseconds. Duration strings may end in `ms` or `s`.
- A string such as `"scale 150ms ease-out 50ms, opacity 100ms"` sets property, duration, optional easing and optional delay. Use `linear`, `ease-in`, `ease-out`, or `ease-in-out`. The host uses quadratic easing in either direction and smoothstep for `ease-in-out` and `ease`.
- For smooth translation, use pixels at both endpoints or percentages at both endpoints. Other unit combinations switch immediately.

## Scope and troubleshooting

The renderer accepts inline props and logs unknown keys. Use React composition for shared styles. Stylesheets, CSS variables, keyframes, `calc()`, and `clamp()` are outside the supported subset. For clickable controls beneath an overlay, set `pointerEvents: "none"` on each decorative node that covers the target.

The [style contract tests](../plugin/tests/style_contract.rs) exercise component creation, updates, state changes, reparenting, and transitions. The [schema test](../packages/bevy-react/tests/styleSchema.test.ts) checks that the Rust field names and TypeScript properties stay in sync.
