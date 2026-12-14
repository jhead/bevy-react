import { createContext } from "react";
import Reconciler from "react-reconciler";
import {
  ContinuousEventPriority,
  DefaultEventPriority,
  DiscreteEventPriority,
} from "react-reconciler/constants";
import type {
  BevyInstance,
  BevyTextInstance,
  ChangeEventData,
  KeyboardEventData,
  PointerEventData,
  ScrollEventData,
  WheelEventData,
} from "./types";
import {
  encodeBatch,
  isBinaryOpsEnabled,
  type BinaryOp,
} from "./protocol";

type Type = string;
type Props = Record<string, unknown>;
type Container = { rootId: number };
type Instance = BevyInstance & {
  initialChildren?: PublicInstance[];
  textChildren?: Set<TextInstance>;
};
type TextInstance = BevyTextInstance;
export type PublicInstance = Instance | TextInstance;
type HostContext = Record<string, never>;
type UpdatePayload = Props;

/** Per-root map of host instances keyed by node id. */
export type BevyInstanceMap = Map<number, PublicInstance>;

/**
 * React 19 event priorities. The host config previously returned a bogus `16`
 * and no-op'd `setCurrentUpdatePriority`, so setState from keydown was never
 * discrete — controlled TextInput updates lagged a stroke and appeared stuck.
 */
let currentUpdatePriority: number = DefaultEventPriority;
let currentEventPriority: number = DefaultEventPriority;

/** Events that must flush sync (keyboard / activation). */
const DISCRETE_EVENTS = new Set([
  "click",
  "press",
  "release",
  "keydown",
  "keyup",
  "focus",
  "blur",
  "change",
]);

const eventReconcilers = new Map<string, BevyReconciler>();

export function bindEventReconciler(rootId: string, reconciler: BevyReconciler): void {
  eventReconcilers.set(rootId, reconciler);
}

export function unbindEventReconciler(rootId: string): void {
  eventReconcilers.delete(rootId);
}

// Allocate in blocks from the same host counter as enum RPCs. Independent
// bundles, hot reloads and worker restarts cannot reuse another root's IDs.
let binaryNextNodeId = 1;
let binaryEndNodeId = 1;
const ID_BLOCK = 256;

/** @internal test helper */
export function resetBinaryNodeIdCounter(next = 1): void {
  binaryNextNodeId = binaryEndNodeId = next;
}

function allocBinaryNodeId(): number {
  if (binaryNextNodeId >= binaryEndNodeId && typeof __react_reserve_node_ids === "function") {
    binaryNextNodeId = __react_reserve_node_ids(ID_BLOCK);
    binaryEndNodeId = binaryNextNodeId + ID_BLOCK;
  }
  return binaryNextNodeId++;
}

/**
 * Deep-compare values for update diffing.
 * Functions are compared by presence only (serialized as boolean flags).
 */
function deepEqual(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (typeof a === "function" && typeof b === "function") return true;
  if (typeof a !== typeof b) return false;
  if (a === null || b === null) return a === b;
  if (typeof a !== "object") return false;

  const aObj = a as Record<string, unknown>;
  const bObj = b as Record<string, unknown>;
  const aKeys = Object.keys(aObj);
  const bKeys = Object.keys(bObj);
  if (aKeys.length !== bKeys.length) return false;
  for (const key of aKeys) {
    if (!Object.prototype.hasOwnProperty.call(bObj, key)) return false;
    if (!deepEqual(aObj[key], bObj[key])) return false;
  }
  return true;
}

/** Coerce a single React text child (string | number | boolean) to content. */
function textChildContent(children: unknown): string | undefined {
  if (typeof children === "string") return children;
  if (typeof children === "number" || typeof children === "boolean") {
    return String(children);
  }
  return undefined;
}

/**
 * Flatten text-only children (including arrays like `["count: ", n]`) to a string.
 * Returns undefined when children include host elements / non-text values.
 */
function flattenTextChildren(children: unknown): string | undefined {
  const single = textChildContent(children);
  if (single !== undefined) return single;
  if (!Array.isArray(children)) return undefined;

  let out = "";
  for (const child of children) {
    if (child == null || child === false || child === true) continue;
    const piece = textChildContent(child);
    if (piece === undefined) return undefined;
    out += piece;
  }
  return out;
}

function isTextInstance(
  child: Instance | TextInstance
): child is TextInstance {
  return !("type" in child);
}

/**
 * Build a props diff for host updates. Returns null when nothing serializable changed.
 * Skips structural `children` (host children) but tracks text content for bevy-text.
 * Treats event handlers as presence flags.
 */
function diffProps(oldProps: Props, newProps: Props): UpdatePayload | null {
  const diff: Props = {};
  let changed = false;

  for (const key of Object.keys(newProps)) {
    if (key === "children" || key === "ref") continue;
    const next = newProps[key];
    const prev = oldProps[key];
    if (typeof next === "function") {
      // Handler presence is what Rust cares about
      if (typeof prev !== "function") {
        diff[key] = next;
        changed = true;
      }
      continue;
    }
    if (!deepEqual(prev, next)) {
      diff[key] = next;
      changed = true;
    }
  }

  for (const key of Object.keys(oldProps)) {
    if (key === "children" || key === "ref") continue;
    if (!(key in newProps)) {
      // Prop removed — include as undefined so serialize/Rust can clear it
      diff[key] = undefined;
      changed = true;
    }
  }

  // Text-only children (string/number/boolean or arrays of those) → content.
  const oldContent = flattenTextChildren(oldProps.children);
  const newContent = flattenTextChildren(newProps.children);
  if (oldContent !== newContent) {
    if (newContent !== undefined) {
      diff.children = newContent;
    } else {
      diff.children = undefined;
    }
    changed = true;
  }

  return changed ? diff : null;
}

/**
 * Serialize props to JSON for the RPC call
 */
function serializeProps(props: Props, type?: string): string {
  const serializable: Record<string, unknown> = {};

  for (const [key, value] of Object.entries(props)) {
    // React 19 passes refs through props. An object ref can point back to this instance.
    if (key === "ref") continue;
    // For text hosts, flatten text-only children into `content`.
    // Do not set content when children include elements — HostText folding handles that.
    if (key === "children") {
      if (type === "bevy-text") {
        const content = flattenTextChildren(value);
        if (content !== undefined) {
          serializable["content"] = content;
        } else if (value === undefined || value === null) {
          serializable["content"] = null;
        }
        // else: mixed/host children — leave content unset; slots sync later
      }
      continue;
    }

    // Cleared props: send null so Rust can remove components
    if (value === undefined) {
      serializable[key] = null;
      continue;
    }

    // For event handlers, just send a boolean flag
    if (typeof value === "function") {
      serializable[key] = true;
      continue;
    }

    serializable[key] = value;
  }

  return JSON.stringify(serializable);
}

/**
 * Event payload from the host (keyboard, pointer, wheel/scroll, or absent).
 */
type HostEventData =
  | KeyboardEventData
  | PointerEventData
  | WheelEventData
  | ScrollEventData
  | ChangeEventData
  | null
  | undefined;

/** Events that bubble from target toward ancestors until `stopPropagation`. */
const BUBBLING_EVENTS = new Set([
  "click",
  "press",
  "release",
  "mousemove",
  "drag",
  "keydown",
  "keyup",
  "wheel",
  "scroll",
]);

function invokeHandler(
  props: Record<string, unknown>,
  event: string,
  synthetic: Record<string, unknown>
): void {
  switch (event) {
    case "click": {
      const onClick = props.onClick;
      if (typeof onClick === "function") onClick(synthetic);
      break;
    }
    case "press": {
      const onPress = props.onPress;
      if (typeof onPress === "function") onPress(synthetic);
      break;
    }
    case "release": {
      const onRelease = props.onRelease;
      if (typeof onRelease === "function") onRelease(synthetic);
      break;
    }
    case "focus": {
      const onFocus = props.onFocus;
      if (typeof onFocus === "function") onFocus();
      break;
    }
    case "blur": {
      const onBlur = props.onBlur;
      if (typeof onBlur === "function") onBlur();
      break;
    }
    case "keydown": {
      const onKeyDown = props.onKeyDown;
      if (typeof onKeyDown === "function") onKeyDown(synthetic);
      break;
    }
    case "keyup": {
      const onKeyUp = props.onKeyUp;
      if (typeof onKeyUp === "function") onKeyUp(synthetic);
      break;
    }
    case "mouseenter": {
      const onHover = props.onHover;
      if (typeof onHover === "function") onHover(synthetic);
      const onMouseEnter = props.onMouseEnter;
      if (typeof onMouseEnter === "function") onMouseEnter(synthetic);
      break;
    }
    case "mouseleave": {
      const onMouseLeave = props.onMouseLeave;
      if (typeof onMouseLeave === "function") onMouseLeave(synthetic);
      break;
    }
    case "mousemove": {
      const onMouseMove = props.onMouseMove;
      if (typeof onMouseMove === "function") onMouseMove(synthetic);
      break;
    }
    case "drag": {
      const onDrag = props.onDrag;
      if (typeof onDrag === "function") onDrag(synthetic);
      break;
    }
    case "wheel": {
      const onWheel = props.onWheel;
      if (typeof onWheel === "function") onWheel(synthetic);
      break;
    }
    case "scroll": {
      const onScroll = props.onScroll;
      if (typeof onScroll === "function") onScroll(synthetic);
      break;
    }
    case "change": {
      const onChange = props.onChange;
      if (typeof onChange === "function") onChange(synthetic);
      break;
    }
    case "input": {
      const onInput = props.onInput;
      if (typeof onInput === "function") onInput(synthetic);
      break;
    }
  }
}

/**
 * Root-scoped event dispatcher called from Rust (via events.ts host bridge).
 * Bubbling events walk `parentId` until `stopPropagation()` or the root.
 *
 * Discrete events (keyboard/click) run under `discreteUpdates` + `flushSyncWork`
 * so controlled inputs commit between keystrokes.
 */
export function dispatchEvent(
  rootId: string,
  nodeId: number,
  event: string,
  data?: HostEventData
) {
  const target = lookupInstance(rootId, nodeId);
  if (!target) {
    return;
  }

  if (!("props" in target) || !target.props) {
    return;
  }

  const run = () => {
    const bubbles = BUBBLING_EVENTS.has(event);
    const state = { stopped: false };
    const payload =
      data && typeof data === "object" ? { ...(data as object) } : {};

    let currentId: number | undefined = nodeId;
    while (currentId !== undefined) {
      const instance = lookupInstance(rootId, currentId);
      if (!instance || !("props" in instance) || !instance.props) {
        break;
      }

      const synthetic: Record<string, unknown> = {
        ...payload,
        type: event,
        target: nodeId,
        currentTarget: currentId,
        stopPropagation: () => {
          state.stopped = true;
        },
      };

      invokeHandler(instance.props, event, synthetic);

      if (!bubbles || state.stopped) {
        break;
      }

      currentId =
        "parentId" in instance
          ? (instance as BevyInstance).parentId
          : undefined;
    }
  };

  const discrete = DISCRETE_EVENTS.has(event);
  const prevEventPriority = currentEventPriority;
  if (discrete) {
    currentEventPriority = DiscreteEventPriority;
  } else if (event === "mousemove" || event === "drag" || event === "wheel") {
    currentEventPriority = ContinuousEventPriority;
  }

  try {
    const eventReconcilerApi = eventReconcilers.get(rootId);
    if (discrete && eventReconcilerApi) {
      eventReconcilerApi.discreteUpdates(run, undefined, undefined, undefined, undefined);
      eventReconcilerApi.flushSyncWork();
    } else {
      run();
    }
  } finally {
    currentEventPriority = prevEventPriority;
  }
}

/**
 * Optional instance lookup injected by roots.ts to avoid a circular import.
 * Falls back to scanning nothing when unset (tests that construct a reconciler
 * directly pass `instanceMap` on the host config instead).
 */
let instanceLookup:
  | ((rootId: string, nodeId: number) => PublicInstance | undefined)
  | null = null;

export function setInstanceLookup(
  fn: (rootId: string, nodeId: number) => PublicInstance | undefined
): void {
  instanceLookup = fn;
}

function lookupInstance(
  rootId: string,
  nodeId: number
): PublicInstance | undefined {
  return instanceLookup?.(rootId, nodeId);
}

class BevyHostConfig {
  readonly useBinary: boolean;
  private pendingOps: BinaryOp[] = [];
  private hidden = new WeakSet<PublicInstance>();

  constructor(readonly props: ReconcilerProps) {
    this.useBinary = isBinaryOpsEnabled(props.binaryOps);
  }

  get instanceMap(): BevyInstanceMap {
    return this.props.instanceMap;
  }

  /** Queue or immediately send a create-node; returns the node id. */
  createNode(type: string, propsJson: string): number {
    if (this.useBinary) {
      const nodeId = allocBinaryNodeId();
      this.pendingOps.push({
        op: "CreateNode",
        nodeId,
        nodeType: type,
        propsJson,
      });
      return nodeId;
    }
    return __react_create_node(this.props.rootId, type, propsJson);
  }

  createText(content: string): number {
    if (this.useBinary) {
      const nodeId = allocBinaryNodeId();
      this.pendingOps.push({ op: "CreateText", nodeId, content });
      return nodeId;
    }
    return __react_create_text(this.props.rootId, content);
  }

  appendChildRpc(parentId: number, childId: number): void {
    if (this.useBinary) {
      this.pendingOps.push({ op: "AppendChild", parentId, childId });
      return;
    }
    __react_append_child(this.props.rootId, parentId, childId);
  }

  insertBeforeRpc(
    parentId: number,
    childId: number,
    beforeId: number
  ): void {
    if (this.useBinary) {
      this.pendingOps.push({
        op: "InsertBefore",
        parentId,
        childId,
        beforeId,
      });
      return;
    }
    __react_insert_before(this.props.rootId, parentId, childId, beforeId);
  }

  removeChildRpc(parentId: number, childId: number): void {
    if (this.useBinary) {
      this.pendingOps.push({ op: "RemoveChild", parentId, childId });
      return;
    }
    __react_remove_child(this.props.rootId, parentId, childId);
  }

  updateNode(nodeId: number, propsJson: string): void {
    if (this.useBinary) {
      this.pendingOps.push({ op: "UpdateNode", nodeId, propsJson });
      return;
    }
    __react_update_node(this.props.rootId, nodeId, propsJson);
  }

  updateText(nodeId: number, content: string): void {
    if (this.useBinary) {
      this.pendingOps.push({ op: "UpdateText", nodeId, content });
      return;
    }
    __react_update_text(this.props.rootId, nodeId, content);
  }

  destroyNode(nodeId: number): void {
    if (this.useBinary) {
      this.pendingOps.push({ op: "DestroyNode", nodeId });
      return;
    }
    __react_destroy_node(this.props.rootId, nodeId);
  }

  flushBinaryCommit(): void {
    if (!this.useBinary || this.pendingOps.length === 0) {
      return;
    }
    const ops = this.pendingOps;
    this.pendingOps = [];
    ops.push({ op: "Commit" });
    const bytes = encodeBatch(this.props.rootId, ops);
    __react_commit_ops(bytes);
  }

  // -------------------
  // Core Configuration
  // -------------------

  supportsMutation = true;
  supportsPersistence = false;
  supportsHydration = false;

  isPrimaryRenderer = true;
  noTimeout = -1;

  // -------------------
  // Scheduling
  // -------------------

  scheduleTimeout = setTimeout;
  cancelTimeout = clearTimeout;
  // Discrete keydown/click flushing uses microtasks (React 19 custom renderers).
  supportsMicrotasks = true;
  scheduleMicrotask = (fn: () => void) => {
    void Promise.resolve().then(fn);
  };
  getCurrentEventPriority = () => currentEventPriority;

  // React expects a Fiber here, not a Bevy host instance.
  getInstanceFromNode = () => null;
  resolveEventType = () => null;
  resolveEventTimeStamp = () => -1;
  beforeActiveInstanceBlur = () => {};
  afterActiveInstanceBlur = () => {};
  prepareScopeUpdate = () => {};
  getInstanceFromScope = () => null;
  // Passive cleanup runs after the binary commit. All host mutations must
  // already have been sent via removeChild / removeChildFromContainer.
  detachDeletedInstance = () => {};

  // -------------------
  // Host Context
  // -------------------

  getRootHostContext = (): HostContext => ({});
  getChildHostContext = (parentContext: HostContext): HostContext =>
    parentContext;

  // -------------------
  // Instance Creation
  // -------------------

  createInstance = (
    type: Type,
    props: Props,
    _rootContainer: Container,
    _hostContext: HostContext
  ): Instance => {
    // React can abandon a render (including a partially completed subtree).
    // No host mutations or entries in the live map until placement commits.
    return { nodeId: -1, type, props, children: [] };
  }

  private mountInstance(instance: Instance): void {
    if (instance.nodeId >= 0) return;
    const children = instance.initialChildren ?? [];
    for (const child of children) {
      if (!isTextInstance(child)) this.mountInstance(child);
    }
    instance.nodeId = this.createNode(instance.type, serializeProps(instance.props, instance.type));
    this.instanceMap.set(instance.nodeId, instance);
    delete instance.initialChildren;
    for (const child of children) this.attachChild(instance, child);
  }

  // The native DestroyNode recursively removes a subtree. Mirror that in JS
  // including bare HostText nodes, which React skips during passive cleanup.
  private destroyTree(instance: Instance): void {
    const stack = [instance];
    while (stack.length) {
      const current = stack.pop()!;
      this.instanceMap.delete(current.nodeId);
      for (const text of current.textChildren ?? []) this.instanceMap.delete(text.nodeId);
      for (const child of current.children) stack.push(child);
    }
    this.destroyNode(instance.nodeId);
  }

  createTextInstance = (
    text: string,
    _rootContainer: Container,
    _hostContext: HostContext
  ): TextInstance => {
    // Defer ECS create until we know the parent. Text under `bevy-text` is folded
    // into the host's content (see appendInitialChild) so UpdateText cannot target
    // a sibling entity while glyphs live on the host.
    return {
      nodeId: -1,
      text,
    };
  }

  // -------------------
  // Instance Updates
  // -------------------

  // Kept for older reconciler typings; react-reconciler 0.32 diffs in commitUpdate.
  prepareUpdate = (
    _instance: Instance,
    _type: Type,
    oldProps: Props,
    newProps: Props
  ): UpdatePayload | null => {
    return diffProps(oldProps, newProps);
  }

  private sendProps(instance: Instance, props: Props): void {
    if (this.hidden.has(instance)) {
      props = { ...props, style: { ...(props.style as object), display: "none" } };
    }
    this.updateNode(instance.nodeId, serializeProps(props, instance.type));
  }

  // React retains the primary subtree while Suspense displays its fallback.
  hideInstance = (instance: Instance): void => {
    this.hidden.add(instance);
    this.sendProps(instance, instance.props);
  };

  unhideInstance = (instance: Instance, props: Props): void => {
    this.hidden.delete(instance);
    this.sendProps(instance, props);
  };

  hideTextInstance = (instance: TextInstance): void => {
    this.hidden.add(instance);
    this.syncText(instance);
  };

  unhideTextInstance = (instance: TextInstance, text: string): void => {
    this.hidden.delete(instance);
    instance.text = text;
    this.syncText(instance);
  };

  commitUpdate = (
    instance: Instance,
    type: Type,
    oldProps: Props,
    newProps: Props
  ): void => {
    // Diff in commit phase (prepareUpdate is unused in reconciler 0.32).
    // Skip RPC when only function identity / identical style objects changed.
    const payload = diffProps(oldProps, newProps);
    if (payload === null) {
      instance.props = newProps;
      return;
    }

    // Send full next props (with cleared keys as null) so Rust can remove stale components.
    // Merge: start from newProps, but ensure removed keys are present as undefined.
    const toSend: Props = { ...newProps };
    for (const key of Object.keys(payload)) {
      if (!(key in newProps)) {
        toSend[key] = undefined;
      }
    }

    this.sendProps(instance, toSend);
    instance.props = newProps;
  }

  commitTextUpdate = (
    textInstance: TextInstance,
    _oldText: string,
    newText: string
  ): void => {
    textInstance.text = newText;
    this.syncText(textInstance);
  }

  private syncText(instance: TextInstance): void {
    if (instance.textHost) {
      this.flushTextSlots(instance.textHost);
    } else if (instance.nodeId >= 0) {
      this.updateText(instance.nodeId, this.hidden.has(instance) ? "" : instance.text);
    }
  }

  // UpdateNode replaces all props. UpdateText leaves styling, event handlers
  // and registered ECS components intact when only a folded glyph changes.
  private flushTextSlots(host: Instance): void {
    const content = (host.textSlots ?? [])
      .map(slot => this.hidden.has(slot) ? "" : slot.text)
      .join("");
    this.updateText(host.nodeId, content);
  }

  resetTextContent = (instance: Instance): void => {
    if (instance.type === "bevy-text") {
      instance.textSlots = [];
      this.updateText(instance.nodeId, "");
    }
  }

  // -------------------
  // Tree Operations
  // -------------------

  appendInitialChild = (parent: Instance, child: Instance | TextInstance): void => {
    (parent.initialChildren ??= []).push(child);
  }

  appendChild = (parent: Instance, child: Instance | TextInstance): void => {
    this.attachChild(parent, child);
  }

  private attachChild = (
    parent: Instance,
    child: Instance | TextInstance
  ): void => {
    if (isTextInstance(child) && parent.type === "bevy-text") {
      child.textHost = parent;
      child.nodeId = parent.nodeId;
      parent.textSlots = (parent.textSlots ?? []).filter(slot => slot !== child);
      parent.textSlots.push(child);
      this.flushTextSlots(parent);
      return;
    }

    if (isTextInstance(child)) {
      if (child.nodeId < 0) {
        child.nodeId = this.createText(child.text);
        this.instanceMap.set(child.nodeId, child);
      }
      (parent.textChildren ??= new Set()).add(child);
      this.appendChildRpc(parent.nodeId, child.nodeId);
      return;
    }

    this.mountInstance(child);
    if (child.parentId === parent.nodeId) {
      const previous = parent.children.indexOf(child);
      if (previous >= 0) parent.children.splice(previous, 1);
    }
    this.appendChildRpc(parent.nodeId, child.nodeId);
    child.parentId = parent.nodeId;
    parent.children.push(child);
  }

  removeChild = (parent: Instance, child: Instance | TextInstance): void => {
    this.detachChild(parent, child);
  }

  removeChildFromContainer = (
    container: Container,
    child: Instance | TextInstance
  ): void => {
    if (isTextInstance(child)) {
      if (child.textHost) {
        const host = child.textHost;
        host.textSlots = (host.textSlots ?? []).filter((s) => s !== child);
        child.textHost = undefined;
        this.flushTextSlots(host);
        return;
      }
      if (child.nodeId >= 0) {
        this.removeChildRpc(container.rootId, child.nodeId);
        this.destroyNode(child.nodeId);
        this.instanceMap.delete(child.nodeId);
      }
      return;
    }

    this.removeChildRpc(container.rootId, child.nodeId);
    this.destroyTree(child);
  }

  private detachChild = (
    parent: Instance,
    child: Instance | TextInstance
  ): void => {
    if (isTextInstance(child) && child.textHost === parent) {
      parent.textSlots = (parent.textSlots ?? []).filter((s) => s !== child);
      child.textHost = undefined;
      this.flushTextSlots(parent);
      return;
    }

    if (isTextInstance(child)) {
      if (child.nodeId >= 0) {
        parent.textChildren?.delete(child);
        this.removeChildRpc(parent.nodeId, child.nodeId);
        this.destroyNode(child.nodeId);
        this.instanceMap.delete(child.nodeId);
      }
      return;
    }

    this.removeChildRpc(parent.nodeId, child.nodeId);
    this.destroyTree(child);
    delete child.parentId;
    const idx = parent.children.findIndex((c) => c.nodeId === child.nodeId);
    if (idx !== -1) {
      parent.children.splice(idx, 1);
    }
  }

  appendChildToContainer = (
    container: Container,
    child: Instance | TextInstance
  ): void => {
    if (isTextInstance(child)) {
      if (child.nodeId < 0) {
        child.nodeId = this.createText(child.text);
        this.instanceMap.set(child.nodeId, child);
      }
      this.appendChildRpc(container.rootId, child.nodeId);
      return;
    }
    this.mountInstance(child);
    this.appendChildRpc(container.rootId, child.nodeId);
    child.parentId = undefined;
  }

  insertBefore = (
    parent: Instance,
    child: Instance | TextInstance,
    beforeChild: Instance | TextInstance
  ): void => {
    if (isTextInstance(child) && parent.type === "bevy-text") {
      child.textHost = parent;
      child.nodeId = parent.nodeId;
      parent.textSlots = parent.textSlots ?? [];
      const existingIdx = parent.textSlots.indexOf(child);
      if (existingIdx !== -1) {
        parent.textSlots.splice(existingIdx, 1);
      }
      const beforeIdx = isTextInstance(beforeChild)
        ? parent.textSlots.indexOf(beforeChild)
        : parent.textSlots.length;
      if (beforeIdx >= 0) {
        parent.textSlots.splice(beforeIdx, 0, child);
      } else {
        parent.textSlots.push(child);
      }
      this.flushTextSlots(parent);
      return;
    }

    if (isTextInstance(child) && child.nodeId < 0) {
      child.nodeId = this.createText(child.text);
      this.instanceMap.set(child.nodeId, child);
    }
    if (isTextInstance(beforeChild) && beforeChild.nodeId < 0) {
      return;
    }

    if (isTextInstance(child)) {
      (parent.textChildren ??= new Set()).add(child);
    } else {
      this.mountInstance(child);
    }
    this.insertBeforeRpc(
      parent.nodeId,
      child.nodeId,
      beforeChild.nodeId
    );

    if (!isTextInstance(child)) {
      child.parentId = parent.nodeId;
      const existingIdx = parent.children.findIndex((c) => c.nodeId === child.nodeId);
      if (existingIdx !== -1) {
        parent.children.splice(existingIdx, 1);
      }
      const beforeIdx = !isTextInstance(beforeChild)
        ? parent.children.findIndex((c) => c.nodeId === beforeChild.nodeId)
        : -1;
      if (beforeIdx !== -1) {
        parent.children.splice(beforeIdx, 0, child);
      } else {
        parent.children.push(child);
      }
    }
  }

  insertInContainerBefore = (
    container: Container,
    child: Instance | TextInstance,
    beforeChild: Instance | TextInstance
  ): void => {
    if (isTextInstance(child) && child.nodeId < 0) {
      child.nodeId = this.createText(child.text);
      this.instanceMap.set(child.nodeId, child);
    }
    if (!isTextInstance(child)) this.mountInstance(child);
    this.insertBeforeRpc(
      container.rootId,
      child.nodeId,
      beforeChild.nodeId
    );
  }

  clearContainer = (_container: Container): void => {
    // Concurrent roots call clearContainer AFTER creating the new tree and
    // BEFORE appendChildToContainer. Despawning here wiped every consumer's
    // first paint (Create → Append → Clear → root append fails). Removals go
    // through removeChild / removeChildFromContainer instead.
  }

  // -------------------
  // Finalization
  // -------------------

  finalizeInitialChildren(
    _instance: Instance,
    _type: Type,
    _props: Props,
    _rootContainer: Container,
    _hostContext: HostContext
  ): boolean {
    return false;
  }

  prepareForCommit = (_containerInfo: Container): Record<string, unknown> | null => {
    return null;
  }

  resetAfterCommit = (_containerInfo: Container): void => {
    this.flushBinaryCommit();
  }

  // -------------------
  // Misc
  // -------------------

  shouldSetTextContent = (type: Type, props: Props): boolean => {
    // Prefer host text content for bevy-text when children are text-only
    // (including `["label: ", n]`). Falls back to HostText folding if React
    // still creates text instances.
    return type === "bevy-text" && flattenTextChildren(props.children) !== undefined;
  };

  getPublicInstance(instance: Instance | TextInstance): PublicInstance {
    return instance;
  }

  preparePortalMount(_containerInfo: Container): void {}

  // -------------------
  // React 18+ / Concurrent Mode
  // -------------------

  maySuspendCommit = () => false;
  preloadInstance = () => true;
  startSuspendingCommit = () => {};
  suspendInstance = () => {};
  waitForCommitToBeReady = () => null;
  NotPendingTransition = null;
  HostTransitionContext = createContext(null) as unknown as Reconciler.ReactContext<null>;
  setCurrentUpdatePriority = (priority: number) => {
    currentUpdatePriority = priority;
  };
  getCurrentUpdatePriority = () => currentUpdatePriority;
  resolveUpdatePriority = () => {
    if (currentEventPriority !== DefaultEventPriority) {
      return currentEventPriority;
    }
    return currentUpdatePriority;
  };
  resetFormInstance = () => {};
  requestPostPaintCallback = () => {};
  shouldAttemptEagerTransition = () => false;
  trackSchedulerEvent = () => {};
};

type ReconcilerProps = {
  rootId: string;
  instanceMap: BevyInstanceMap;
  /**
   * When true, batch host mutations into one BRRP frame per commit.
   * When omitted: `__BEVY_REACT_BINARY_OPS`, else auto-detect
   * `__react_commit_ops`. Pass `false` to force per-op enum natives.
   */
  binaryOps?: boolean;
};

// react-reconciler 0.32.0 uses ten createContainer arguments and exposes
// synchronous updates. @types 0.32.3 additionally lists a transition
// indicator and omits the sync methods, so narrow only these signatures.
type Renderer = Reconciler.Reconciler<Container, Instance, TextInstance, never, never, PublicInstance>;
type ContainerArgs = Parameters<Renderer["createContainer"]>;
type ContainerArgs32 = ContainerArgs extends [...infer Head, unknown, infer Callbacks]
  ? [...Head, Callbacks]
  : never;
export type BevyReconciler = Omit<Renderer, "createContainer"> & {
  createContainer(...args: ContainerArgs32): ReturnType<Renderer["createContainer"]>;
  updateContainerSync: Renderer["updateContainer"];
  flushSyncWork(): void;
};

export function createBevyReconciler(props: ReconcilerProps): BevyReconciler {
  const host = new BevyHostConfig(props);
  return Reconciler<Type, Props, Container, Instance, TextInstance, never, never, never,
    PublicInstance, HostContext, never, number, number, null>(host) as unknown as BevyReconciler;
}

export type { ReconcilerProps as BevyReconcilerProps };
