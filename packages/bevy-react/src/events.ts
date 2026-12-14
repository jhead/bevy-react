/**
 * Host → JS event bridge.
 *
 * Rust registers `__react_register_event_dispatcher` / `__react_flush_events`.
 * Call `installEventDispatcher()` once (from `createBevyApp`) so the host can
 * deliver structured events without eval/import string interpolation.
 */

import { dispatchEvent } from "./reconciler";
import type {
  KeyboardEventData,
  PointerEventData,
  ScrollEventData,
  WheelEventData,
} from "./types";

export type PointerEventPayload = PointerEventData;
export type KeyboardEventPayload = KeyboardEventData;
export type WheelEventPayload = WheelEventData;
export type ScrollEventPayload = ScrollEventData;

export type HostEventPayload =
  | PointerEventPayload
  | KeyboardEventPayload
  | WheelEventPayload
  | ScrollEventPayload
  | null;

type EventDispatcher = (
  rootId: string,
  nodeId: number,
  eventType: string,
  payload: HostEventPayload
) => void;

declare function __react_register_event_dispatcher(callback: EventDispatcher): void;

// Each ESM bundle has its own instance lookup and reconciler. Route the
// single host callback to the renderer that mounted the target root.
const realm = globalThis as typeof globalThis & {
  __bevyReactRoutes?: Map<string, typeof dispatchEvent>;
};
const routes = (realm.__bevyReactRoutes ??= new Map<string, typeof dispatchEvent>());

export function registerRootEvents(rootId: string): void {
  routes.set(rootId, dispatchEvent);
}

export function unregisterRootEvents(rootId: string): void {
  if (routes.get(rootId) === dispatchEvent) routes.delete(rootId);
}

/**
 * Forward host events into the reconciler's per-root instance map.
 * Event type names match what Rust enqueues: click, press, release, focus, blur,
 * mouseenter, mouseleave, mousemove, drag, keydown, keyup, wheel, scroll.
 */
export function hostDispatchEvent(
  rootId: string,
  nodeId: number,
  eventType: string,
  payload: HostEventPayload
): void {
  routes.get(rootId)?.(rootId, nodeId, eventType, payload ?? undefined);
}

/**
 * Register the host→JS callback with the Rust native bridge.
 * Safe to call multiple times across independent bundles.
 */
export function installEventDispatcher(): void {
  if (typeof __react_register_event_dispatcher !== "function") {
    console.warn(
      "[bevy-react] __react_register_event_dispatcher is not available yet"
    );
    return;
  }

  __react_register_event_dispatcher(hostDispatchEvent);
}

/**
 * Request keyboard focus for a node via the host bridge.
 * Prefer this over relying on pointer press when focusing programmatically.
 */
export function requestFocus(nodeId: number, rootId?: string): void {
  if (typeof __react_request_focus !== "function") {
    console.warn("[bevy-react] __react_request_focus is not available yet");
    return;
  }
  __react_request_focus(nodeId, rootId);
}

/**
 * Clear keyboard focus via the host bridge.
 */
export function requestBlur(): void {
  if (typeof __react_request_blur !== "function") {
    console.warn("[bevy-react] __react_request_blur is not available yet");
    return;
  }
  __react_request_blur();
}
