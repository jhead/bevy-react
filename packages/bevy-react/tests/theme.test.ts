import { createElement, useEffect, type ReactNode } from "react";
import { afterEach, beforeEach, expect, it } from "vitest";
import {
  createTheme,
  ensureRoot,
  hostDispatchBridge,
  unmountRoot,
  useViewport,
  type Viewport,
} from "../src";
import { installMockReactGlobals } from "./mockReactGlobals";

beforeEach(() => {
  installMockReactGlobals({ commitOps: false });
});

afterEach(() => {
  unmountRoot("theme");
  hostDispatchBridge("bevy-react:viewport", null);
});

function render(node: ReactNode) {
  const { reconciler, fiberRoot } = ensureRoot("theme");
  reconciler.updateContainerSync(node, fiberRoot, null, null);
  reconciler.flushSyncWork();
  reconciler.flushPassiveEffects();
  return reconciler;
}

it("scopes theme changes to consumers under the nearest provider", () => {
  const { Provider, useTheme } = createTheme({ color: "white" });
  const seen = new Map<string, string>();
  function Probe({ id }: { id: string }) {
    seen.set(id, useTheme().color);
    return null;
  }
  const child = createElement(Probe, { id: "outer" });
  const tree = (color: string) =>
    createElement(
      Provider,
      { value: { color } },
      child,
      createElement(
        Provider,
        { value: { color: "gold" } },
        createElement(Probe, { id: "inner" })
      )
    );

  render(child);
  expect(seen.get("outer")).toBe("white");
  render(tree("blue"));
  expect(seen.get("outer")).toBe("blue");
  expect(seen.get("inner")).toBe("gold");
  render(tree("green"));
  expect(seen.get("outer")).toBe("green");
  expect(seen.get("inner")).toBe("gold");
});

it("reacts to initial size, resize, and loss of the primary window", () => {
  const sizes: (Viewport | null)[] = [];
  function Probe() {
    const viewport = useViewport();
    useEffect(() => {
      sizes.push(viewport);
    }, [viewport]);
    return null;
  }
  const reconciler = render(createElement(Probe));
  const initial = { width: 800, height: 600, scaleFactor: 2 };
  const resized = { width: 480, height: 320, scaleFactor: 1 };
  for (const viewport of [initial, resized, null]) {
    hostDispatchBridge("bevy-react:viewport", viewport);
    reconciler.flushSyncWork();
    reconciler.flushPassiveEffects();
  }
  expect(sizes).toEqual([null, initial, resized, null]);
});
