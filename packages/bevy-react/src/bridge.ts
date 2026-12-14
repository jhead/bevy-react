/**
 * Rust ↔ React data bridge.
 *
 * Host pushes named JSON channels via `ReactBridge::publish` / resource stores /
 * query stores; JS subscribes with `subscribeBridge` / `useBridgeState` /
 * `useResource` / `useQuery`.
 * JS invokes registered Rust handlers with `callNative(name, args)` (Promise).
 *
 * Call `installBridgeDispatcher()` once (from `createBevyApp`) so state flushes
 * and call results reach subscribers / resolvers.
 */

import { useCallback, useRef, useSyncExternalStore } from "react";

type BridgeDispatcher = (channel: string, value: unknown) => void;
type BridgeCallResolver = (callId: number, value: unknown) => void;
type BridgeListener = (value: unknown) => void;

type PendingCall = {
  owner: object;
  timeout: number;
  resolve: (value: unknown) => void;
  reject: (reason: unknown) => void;
};

// Independently bundled renderers run in one Boa realm. Keep one state store
// and one request ID space there, while retaining ownership for teardown.
type BridgeState = {
  listeners: Map<string, Set<BridgeListener>>;
  snapshots: Map<string, unknown>;
  nextCallId: number;
  pendingCalls: Map<number, PendingCall>;
  installed?: typeof __react_register_bridge_dispatcher;
};
const realm = globalThis as typeof globalThis & {
  __bevyReactBridge?: BridgeState;
};
const bridge: BridgeState = (realm.__bevyReactBridge ??= {
  listeners: new Map(),
  snapshots: new Map(),
  nextCallId: 1,
  pendingCalls: new Map(),
});
const { listeners, snapshots, pendingCalls } = bridge;
const owner = {};

function rejectPending(id: number, error: unknown): void {
  const call = pendingCalls.get(id);
  if (!call) return;
  pendingCalls.delete(id);
  clearTimeout(call.timeout);
  call.reject(error);
}

/** Cancel unresolved promises when this bundle's last root is unmounted. */
export function cancelPendingCalls(): void {
  for (const [id, call] of pendingCalls) {
    if (call.owner === owner) {
      rejectPending(id, new Error("React application unmounted"));
    }
  }
}

declare function __react_register_bridge_dispatcher(
  callback: BridgeDispatcher
): void;
declare function __react_register_bridge_call_resolver(
  callback: BridgeCallResolver
): void;
declare function __react_call(
  name: string,
  argsJson: string,
  callId: number
): void;

function notify(channel: string, value: unknown): void {
  snapshots.set(channel, value);
  const set = listeners.get(channel);
  if (!set) {
    return;
  }
  for (const listener of [...set]) {
    try {
      listener(value);
    } catch (error) {
      console.error("[bevy-react] Bridge listener failed", channel, error);
    }
  }
}

/**
 * Forward host state updates into the in-memory channel store.
 */
export function hostDispatchBridge(channel: string, value: unknown): void {
  notify(channel, value);
}

/**
 * Resolve a pending `callNative` promise when the host flushes a call result.
 */
export function hostResolveBridgeCall(callId: number, value: unknown): void {
  const pending = pendingCalls.get(callId);
  if (!pending) {
    return;
  }
  pendingCalls.delete(callId);
  clearTimeout(pending.timeout);
  if (
    value !== null &&
    typeof value === "object" &&
    "error" in value &&
    typeof (value as { error: unknown }).error === "string" &&
    Object.keys(value as object).length === 1
  ) {
    pending.reject(new Error((value as { error: string }).error));
    return;
  }
  pending.resolve(value);
}

/**
 * Register the host→JS bridge dispatcher and call resolver. Safe to call multiple times.
 */
export function installBridgeDispatcher(): void {
  if (typeof __react_register_bridge_dispatcher !== "function") {
    console.warn(
      "[bevy-react] __react_register_bridge_dispatcher is not available yet"
    );
  } else if (bridge.installed !== __react_register_bridge_dispatcher) {
    __react_register_bridge_dispatcher(hostDispatchBridge);
    bridge.installed = __react_register_bridge_dispatcher;
  }

  if (typeof __react_register_bridge_call_resolver !== "function") {
    console.warn(
      "[bevy-react] __react_register_bridge_call_resolver is not available yet"
    );
  } else {
    __react_register_bridge_call_resolver(hostResolveBridgeCall);
  }
}

/**
 * Subscribe to a named bridge channel. Returns an unsubscribe function.
 * If a snapshot already exists, the listener is invoked immediately.
 */
export function subscribeBridge(
  channel: string,
  listener: BridgeListener
): () => void {
  const unsubscribe = listen(channel, listener);
  if (snapshots.has(channel)) {
    try {
      listener(snapshots.get(channel));
    } catch (error) {
      unsubscribe();
      throw error;
    }
  }
  return unsubscribe;
}

// useSyncExternalStore checks the current snapshot itself at subscription.
function listen(channel: string, listener: BridgeListener): () => void {
  let set = listeners.get(channel);
  if (!set) {
    set = new Set();
    listeners.set(channel, set);
  }
  set.add(listener);

  return () => {
    set!.delete(listener);
    if (set!.size === 0) {
      listeners.delete(channel);
    }
  };
}

/**
 * Latest snapshot for a channel, if any has been published.
 */
export function getBridgeState<T = unknown>(channel: string): T | undefined {
  return snapshots.get(channel) as T | undefined;
}

/**
 * Invoke a Rust handler registered with `ReactBridge::register`.
 * Returns a Promise that resolves with the handler's JSON return value
 * after the next Bevy frame flush. The default timeout is 30 seconds. A
 * timeout discards a late result but cannot undo an executed Rust command.
 */
export function callNative<T = unknown>(
  name: string,
  args?: unknown,
  { timeoutMs = 30_000 }: { timeoutMs?: number } = {}
): Promise<T> {
  if (typeof __react_call !== "function") {
    console.warn("[bevy-react] __react_call is not available yet");
    return Promise.reject(new Error("__react_call is not available"));
  }

  if (!Number.isFinite(timeoutMs) || timeoutMs <= 0) {
    return Promise.reject(new RangeError("timeoutMs must be positive and finite"));
  }
  const callId = bridge.nextCallId++;
  return new Promise<T>((resolve, reject) => {
    const json = JSON.stringify(args ?? null);
    if (json === undefined) throw new TypeError("Native command arguments must be JSON");
    const timeout = setTimeout(() => {
      rejectPending(callId, new Error(`Native command '${name}' timed out`));
    }, timeoutMs);
    pendingCalls.set(callId, {
      owner,
      timeout,
      resolve: (value) => resolve(value as T),
      reject,
    });
    try {
      __react_call(name, json, callId);
    } catch (error) {
      rejectPending(callId, error);
    }
  });
}

/**
 * React hook that mirrors a bridge channel into component state.
 *
 * Pass an optional `selector` to subscribe to a derived slice. The selected
 * value is cached with `Object.is` against the previous selection so
 * referentially equal results do not retrigger renders.
 */
export function useBridgeState<T>(channel: string, initial: T): T;
export function useBridgeState<T, S>(
  channel: string,
  initial: T,
  selector: (state: T) => S
): S;
export function useBridgeState<T, S = T>(
  channel: string,
  initial: T,
  selector?: (state: T) => S
): S {
  const select = (state: T) => selector ? selector(state) : state as unknown as S;
  const cacheRef = useRef<{ raw: T; selected: S; selector: typeof selector } | null>(null);

  const subscribe = useCallback(
    (onStoreChange: () => void) => listen(channel, onStoreChange),
    [channel]
  );
  return useSyncExternalStore(
    subscribe,
    () => {
      const raw = snapshots.has(channel) ? snapshots.get(channel) as T : initial;
      const cached = cacheRef.current;
      if (cached && cached.selector === selector && Object.is(cached.raw, raw)) {
        return cached.selected;
      }
      const selected = select(raw);
      if (cached && Object.is(cached.selected, selected)) {
        cacheRef.current = { raw, selected: cached.selected, selector };
        return cached.selected;
      }
      cacheRef.current = { raw, selected, selector };
      return selected;
    },
    () => select(initial)
  );
}

/**
 * Subscribe to an ECS-backed resource store published under `storeKey`.
 *
 * Alias of {@link useBridgeState} for the `register_resource_store` path.
 */
export const useResource: typeof useBridgeState = useBridgeState;

/**
 * Subscribe to an ECS query store published under `key`.
 *
 * Alias of {@link useBridgeState} for the `register_query_store` /
 * `register_query_store_each_frame` path.
 */
export const useQuery: typeof useBridgeState = useBridgeState;
