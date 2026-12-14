import { createElement, useState, useEffect } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { installMockReactGlobals } from "./mockReactGlobals";

type Renderer = typeof import("../src");
type Dispatch = typeof import("../src").hostDispatchEvent;
type Resolve = typeof import("../src").hostResolveBridgeCall;

describe("independent renderer bundles in one Boa context", () => {
  let dispatch: Dispatch;
  let resolve: Resolve;
  const calls: number[] = [];
  const sockets = vi.fn();

  beforeEach(() => {
    vi.resetModules();
    calls.length = 0;
    installMockReactGlobals({ commitOps: false });
    vi.stubGlobal("__react_register_event_dispatcher", (cb: Dispatch) => { dispatch = cb; });
    vi.stubGlobal("__react_register_bridge_dispatcher", (cb: (key: string, value: number) => void) => cb("hud", 42));
    vi.stubGlobal("__react_register_bridge_call_resolver", (cb: Resolve) => { resolve = cb; });
    vi.stubGlobal("__react_call", (_name: string, _args: string, id: number) => calls.push(id));
    vi.stubGlobal("WebSocket", sockets);
  });

  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  function mount(renderer: Renderer, id: string) {
    const cleanup = vi.fn();
    let count = 0;
    function Counter() {
      const [value, setValue] = useState(0);
      useEffect(() => cleanup, []);
      count = value;
      return createElement("bevy-button", { onClick: () => setValue(v => v + 1) });
    }
    renderer.installEventDispatcher();
    renderer.installBridgeDispatcher();
    const root = renderer.ensureRoot(id);
    root.reconciler.updateContainerSync(createElement(Counter), root.fiberRoot, null, null);
    root.reconciler.flushSyncWork();
    const [node] = root.instanceMap.keys();
    return { click: () => dispatch(id, node, "click", null), count: () => count, cleanup };
  }

  it("reports a failed render to the owning root and the host", async () => {
    const renderer = await import("../src");
    const host = vi.fn();
    const failed = vi.fn();
    vi.stubGlobal("__react_report_error", host);
    function Broken(): never { throw new Error("UI failed"); }
    const app = renderer.createBevyApp(createElement(Broken));
    app.render("failed", failed);
    await vi.waitFor(() => expect(failed).toHaveBeenCalledWith("UI failed"));
    expect(host).toHaveBeenCalledWith("UI failed", expect.any(String));
    app.unmount("failed");
  });

  it("decodes Bevy 0.17 entity indices without rounding large handles", async () => {
    const { entityFromBits, resolveEntity } = await import("../src");
    const bits = 3 * 2 ** 32 + 0xffff_fff8;
    expect(entityFromBits(bits, 9)).toEqual({ bits, index: 7, generation: 3, nodeId: 9 });
    expect(() => entityFromBits(2 ** 53, 9)).toThrow(RangeError);
    vi.stubGlobal("__react_entity_id", () => 2 ** 53);
    expect(resolveEntity(9)).toBeNull();
  });

  it("releases the inspector socket on final unmount and reconnects on remount", async () => {
    const close = vi.fn();
    vi.stubGlobal("__BEVY_REACT_DEVTOOLS", true);
    vi.stubGlobal("WebSocket", class { close = close; });
    const renderer = await import("../src");
    mount(renderer, "one");
    mount(renderer, "two");
    renderer.unmountRoot("one");
    expect(close).not.toHaveBeenCalled();
    renderer.unmountRoot("two");
    expect(close).toHaveBeenCalledOnce();
    mount(renderer, "three");
    renderer.unmountRoot("three");
    expect(close).toHaveBeenCalledTimes(2);
  });

  it("routes to each root and flushes the correct reconciler", async () => {
    const a = await import("../src");
    const one = mount(a, "one");
    const two = mount(a, "two");
    vi.resetModules();
    const b = await import("../src");
    const three = mount(b, "three");
    one.click();
    two.click();
    two.click();
    three.click();
    expect([one.count(), two.count(), three.count()]).toEqual([1, 2, 1]);
    a.unmountRoot("one");
    one.click();
    expect(one.cleanup).toHaveBeenCalledOnce();
    expect(one.count()).toBe(1);
    a.unmountRoot("two");
    three.click();
    expect(three.count()).toBe(2);
    b.unmountRoot("three");
    expect(sockets).not.toHaveBeenCalled();
  });

  it("replays snapshots and resolves responses out of order across bundles", async () => {
    const a = await import("../src");
    mount(a, "a");
    const first = a.callNative("test-a");
    vi.resetModules();
    const b = await import("../src");
    mount(b, "b");
    expect(b.getBridgeState("hud")).toBe(42);
    const second = b.callNative("test-b");
    expect(calls[0]).not.toEqual(calls[1]);
    resolve(calls[1], 2);
    resolve(calls[0], 1);
    await expect(Promise.all([first, second])).resolves.toEqual([1, 2]);
    const abandoned = a.callNative("abandoned");
    const live = b.callNative("live");
    a.unmountRoot("a");
    resolve(calls[2], "too late");
    resolve(calls[3], 3);
    await expect(abandoned).rejects.toThrow(/unmounted/);
    await expect(live).resolves.toBe(3);
    b.unmountRoot("b");
  });

  it("clears pending calls on timeout and host exceptions", async () => {
    const renderer = await import("../src");
    renderer.installBridgeDispatcher();
    vi.useFakeTimers();
    const pending = renderer.callNative("slow", null, { timeoutMs: 25 });
    vi.advanceTimersByTime(25);
    await expect(pending).rejects.toThrow(/timed out/);
    resolve(calls[0], "too late");
    vi.stubGlobal("__react_call", () => { throw new Error("host offline"); });
    await expect(renderer.callNative("bad")).rejects.toThrow(/host offline/);
    expect(vi.getTimerCount()).toBe(0);
  });
});
