/**
 * Native functions exposed by Rust to the JS global scope.
 * These are the RPC interface between React and Bevy.
 */
declare global {
  const console: {
    log: (...args: unknown[]) => void;
    warn: (...args: unknown[]) => void;
    error: (...args: unknown[]) => void;
  };

  function setTimeout(callback: () => void, delay?: number): number;
  function clearTimeout(handle: number): void;
  function setInterval(callback: () => void, delay?: number): number;
  function clearInterval(handle: number): void;

  class TextEncoder {
    encode(input?: string): Uint8Array;
  }

  class TextDecoder {
    constructor(label?: string, options?: { fatal?: boolean });
    decode(input?: AllowSharedBufferSource): string;
  }

  type AllowSharedBufferSource = ArrayBuffer | ArrayBufferView;

  /**
   * Browser-like WebSocket (shimmed in Boa via tokio-tungstenite when the
   * `websocket` Cargo feature is enabled).
   */
  class WebSocket {
    static readonly CONNECTING: 0;
    static readonly OPEN: 1;
    static readonly CLOSING: 2;
    static readonly CLOSED: 3;
    readonly CONNECTING: 0;
    readonly OPEN: 1;
    readonly CLOSING: 2;
    readonly CLOSED: 3;
    readonly readyState: number;
    onopen: ((ev?: unknown) => void) | null;
    onmessage: ((ev: { data?: unknown }) => void) | null;
    onerror: ((ev?: unknown) => void) | null;
    onclose: ((ev?: unknown) => void) | null;
    constructor(url: string, protocols?: string | string[]);
    send(data: string): void;
    close(code?: number, reason?: string): void;
  }
  
  /**
   * Creates a UI node (NodeBundle, ButtonBundle, ImageBundle, etc.)
   * @param type - The node type: "node", "button", "image"
   * @param propsJson - JSON string of props including style
   * @returns The node ID for future reference
   */
  function __react_create_node(rootId: string, type: string, propsJson: string): number;

  /**
   * Creates a text node (TextBundle)
   * @param content - The text content to display
   * @returns The node ID for future reference
   */
  function __react_create_text(rootId: string, content: string): number;

  /**
   * Appends a child node to a parent node
   * @param parentId - The parent node ID (0 for root container)
   * @param childId - The child node ID to append
   */
  function __react_append_child(rootId: string, parentId: number, childId: number): void;

  /**
   * Inserts a child node before another child in a parent node
   * @param parentId - The parent node ID (0 for root container)
   * @param childId - The child node ID to insert
   * @param beforeId - The node ID to insert before
   */
  function __react_insert_before(rootId: string, parentId: number, childId: number, beforeId: number): void;

  /**
   * Removes a child node from a parent node
   * @param parentId - The parent node ID
   * @param childId - The child node ID to remove
   */
  function __react_remove_child(rootId: string, parentId: number, childId: number): void;

  /**
   * Updates a node's props
   * @param nodeId - The node ID to update
   * @param propsJson - JSON string of updated props
   */
  function __react_update_node(rootId: string, nodeId: number, propsJson: string): void;

  /**
   * Updates a text node's content
   * @param nodeId - The text node ID to update
   * @param content - The new text content
   */
  function __react_update_text(rootId: string, nodeId: number, content: string): void;

  /**
   * Destroys a node and its resources
   * @param nodeId - The node ID to destroy
   */
  function __react_destroy_node(rootId: string, nodeId: number): void;

  /**
   * Clears all nodes from the root container
   */
  function __react_clear_container(rootId: string): void;

  /**
   * Commit one BRRP binary batch (host built with `--features binary_ops`).
   * Decodes into the same ReactClientProto channel as the per-op natives.
   */
  function __react_reserve_node_ids(count: number): number;
  function __react_commit_ops(bytes: Uint8Array | ArrayBuffer): void;

  /**
   * Override binary commit auto-detect.
   * Truthy (`true` | `1` | `"1"`): force BRRP. Any other set value: force enum.
   * Ignored when `createBevyApp({ binaryOps })` / `createBevyReconciler({ binaryOps })`
   * sets an explicit option. When unset, binary is used iff `__react_commit_ops` exists.
   */
  // eslint-disable-next-line no-var
  var __BEVY_REACT_BINARY_OPS: boolean | number | string | undefined;

  /**
   * Registers a callback the host invokes when draining the React event queue.
   */
  function __react_register_event_dispatcher(
    callback: (
      rootId: string,
      nodeId: number,
      eventType: string,
      payload: unknown
    ) => void
  ): void;

  /**
   * Drains the host event queue and invokes the registered dispatcher.
   */
  function __react_flush_events(): void;

  /**
   * Request keyboard focus for a React node (host applies focus/blur events).
   * @param nodeId - React node id to focus
   * @param rootId - Optional React root id; resolved from the entity tree when omitted
   */
  function __react_request_focus(nodeId: number, rootId?: string): void;

  /**
   * Clear keyboard focus (host emits blur for the previously focused node).
   */
  function __react_request_blur(): void;

  /**
   * Registers a callback the host invokes when flushing bridge state channels.
   */
  function __react_register_bridge_dispatcher(
    callback: (channel: string, value: unknown) => void
  ): void;

  /**
   * Drains dirty bridge channels and invokes the registered dispatcher.
   */
  function __react_flush_bridge(): void;

  /**
   * Enqueue a call to a Rust handler registered via `ReactBridge::register`.
   * @param name - Handler name
   * @param argsJson - JSON-encoded argument (any JSON value)
   */
  function __react_call(name: string, argsJson: string, callId?: number): void;

  /**
   * Report a JS / React error to the Bevy host (`JsRuntimeError` + in-game overlay).
   * @param message - Human-readable error message
   * @param stack - Optional stack trace text
   */
  function __react_report_error(message: string, stack?: string): void;

  /**
   * Resolve a React node id to Bevy `Entity::to_bits()`.
   * Returns `null` until the ECS entity has been spawned.
   */
  function __react_entity_id(nodeId: number): number | null;
}

export {};

