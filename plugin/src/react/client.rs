use boa_gc::{Finalize, Trace, empty_trace};
use std::collections::VecDeque;
use std::sync::Weak;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Global counter for node IDs (used across threads)
static NODE_ID_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Thread-safe client for sending React RPC messages to the Bevy main thread.
///
/// The receiver owns the queue. An entire BRRP commit is appended under one lock.
/// Consumers take a snapshot each frame, so a busy producer cannot extend a frame
/// indefinitely. No locks are held while Bevy applies the operations.
#[derive(Clone, Debug, Finalize)]
pub struct ReactClient {
    queue: Weak<Mutex<VecDeque<ReactClientProto>>>,
}

unsafe impl Trace for ReactClient {
    empty_trace!();
}

/// RPC Protocol messages from JS React reconciler to Bevy
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReactClientProto {
    /// Create a UI node (NodeBundle, ButtonBundle, etc.)
    CreateNode {
        root_id: String,
        node_id: u64,
        node_type: String,
        props_json: String,
    },
    /// Create a text node
    CreateText {
        root_id: String,
        node_id: u64,
        content: String,
    },
    /// Append a child to a parent node
    AppendChild {
        root_id: String,
        parent_id: u64,
        child_id: u64,
    },
    /// Insert a child before another child in a parent node
    InsertBefore {
        root_id: String,
        parent_id: u64,
        child_id: u64,
        before_id: u64,
    },
    /// Remove a child from a parent node
    RemoveChild {
        root_id: String,
        parent_id: u64,
        child_id: u64,
    },
    /// Update node properties
    UpdateNode {
        root_id: String,
        node_id: u64,
        props_json: String,
    },
    /// Update text content
    UpdateText {
        root_id: String,
        node_id: u64,
        content: String,
    },
    /// Destroy a node
    DestroyNode { root_id: String, node_id: u64 },
    /// Clear the container (root)
    ClearContainer { root_id: String },
    /// Signal that a batch of operations is complete
    Complete,
}

/// Thread-safe receiver wrapper for the Bevy system.
pub struct ReactClientReceiver {
    queue: Arc<Mutex<VecDeque<ReactClientProto>>>,
}

impl ReactClientReceiver {
    /// Try to receive the next message without blocking on an empty queue.
    pub fn try_recv(&self) -> Option<ReactClientProto> {
        self.queue.lock().ok()?.pop_front()
    }

    /// Number of operations waiting for the next frame.
    pub fn pending_len(&self) -> usize {
        self.queue.lock().map_or(0, |q| q.len())
    }

    pub(crate) fn drain(&self) -> VecDeque<ReactClientProto> {
        self.queue
            .lock()
            .map(|mut q| std::mem::take(&mut *q))
            .unwrap_or_default()
    }
}

impl ReactClient {
    /// Create a new ReactClient and its corresponding receiver.
    pub fn new() -> (ReactClient, ReactClientReceiver) {
        let queue = Arc::new(Mutex::new(VecDeque::new()));
        (
            ReactClient {
                queue: Arc::downgrade(&queue),
            },
            ReactClientReceiver { queue },
        )
    }

    /// Request a new unique node ID (thread-safe atomic operation).
    pub fn next_id(&self) -> u64 {
        self.reserve_ids(1)
    }

    /// Allocate one contiguous range for a JS renderer instance.
    pub(crate) fn reserve_ids(&self, count: u64) -> u64 {
        NODE_ID_COUNTER.fetch_add(count, Ordering::Relaxed) + 1
    }

    fn send(&self, msg: ReactClientProto) {
        self.enqueue(std::iter::once(msg));
    }

    fn enqueue(&self, messages: impl IntoIterator<Item = ReactClientProto>) {
        let Some(queue) = self.queue.upgrade() else {
            log::warn!("React receiver dropped");
            return;
        };
        let mut queue = queue.lock().expect("React queue poisoned");
        let previous = queue.len();
        queue.extend(messages);
        // Log once on crossing the threshold. Dropping arbitrary mutations would
        // leave React and ECS out of sync, and a blocking producer can deadlock WASM.
        const WARN_DEPTH: usize = 16_384;
        if previous < WARN_DEPTH && queue.len() >= WARN_DEPTH {
            log::warn!("React backlog reached {} pending operations", queue.len());
        }
    }

    /// Create a new UI node
    pub fn create_node(&self, root_id: String, node_type: String, props_json: String) -> u64 {
        let node_id = self.next_id();
        log::debug!(
            "ReactClient::create_node id={} type={} props={}",
            node_id,
            node_type,
            props_json
        );
        self.send(ReactClientProto::CreateNode {
            root_id,
            node_id,
            node_type,
            props_json,
        });
        node_id
    }

    /// Create a new text node
    pub fn create_text(&self, root_id: String, content: String) -> u64 {
        let node_id = self.next_id();
        log::debug!(
            "ReactClient::create_text id={} content={}",
            node_id,
            content
        );
        self.send(ReactClientProto::CreateText {
            root_id,
            node_id,
            content,
        });
        node_id
    }

    /// Append a child to a parent
    pub fn append_child(&self, root_id: String, parent_id: u64, child_id: u64) {
        log::debug!(
            "ReactClient::append_child parent={} child={}",
            parent_id,
            child_id
        );
        self.send(ReactClientProto::AppendChild {
            root_id,
            parent_id,
            child_id,
        });
    }

    /// Insert a child before another child
    pub fn insert_before(&self, root_id: String, parent_id: u64, child_id: u64, before_id: u64) {
        log::debug!(
            "ReactClient::insert_before parent={} child={} before={}",
            parent_id,
            child_id,
            before_id
        );
        self.send(ReactClientProto::InsertBefore {
            root_id,
            parent_id,
            child_id,
            before_id,
        });
    }

    /// Remove a child from a parent
    pub fn remove_child(&self, root_id: String, parent_id: u64, child_id: u64) {
        log::debug!(
            "ReactClient::remove_child parent={} child={}",
            parent_id,
            child_id
        );
        self.send(ReactClientProto::RemoveChild {
            root_id,
            parent_id,
            child_id,
        });
    }

    /// Update node properties
    pub fn update_node(&self, root_id: String, node_id: u64, props_json: String) {
        log::debug!(
            "ReactClient::update_node id={} props={}",
            node_id,
            props_json
        );
        self.send(ReactClientProto::UpdateNode {
            root_id,
            node_id,
            props_json,
        });
    }

    /// Update text content
    pub fn update_text(&self, root_id: String, node_id: u64, content: String) {
        log::debug!(
            "ReactClient::update_text id={} content={}",
            node_id,
            content
        );
        self.send(ReactClientProto::UpdateText {
            root_id,
            node_id,
            content,
        });
    }

    /// Destroy a node
    pub fn destroy_node(&self, root_id: String, node_id: u64) {
        log::debug!("ReactClient::destroy_node id={}", node_id);
        self.send(ReactClientProto::DestroyNode { root_id, node_id });
    }

    /// Clear the container
    pub fn clear_container(&self, root_id: String) {
        log::debug!("ReactClient::clear_container");
        self.send(ReactClientProto::ClearContainer { root_id });
    }

    /// Signal completion
    pub fn complete(&self) {
        self.send(ReactClientProto::Complete);
    }

    /// Decode a BRRP binary batch and enqueue the resulting RPC messages.
    ///
    /// Used by the `binary_ops` feature path (`__react_commit_ops`). Per-op
    /// natives remain available as a dual path (force with `binaryOps: false`).
    ///
    /// Advances `NODE_ID_COUNTER` past any create ids so a later enum-path
    /// allocation cannot collide with JS-allocated binary ids.
    pub fn commit_binary_ops(&self, bytes: &[u8]) -> Result<(), crate::react::proto::DecodeError> {
        let msgs = crate::react::proto::decode_protos(bytes)?;
        if let Some(id) = msgs.iter().filter_map(proto_node_id).max() {
            NODE_ID_COUNTER.fetch_max(id, Ordering::Relaxed);
        }
        self.enqueue(msgs);
        Ok(())
    }
}

fn proto_node_id(msg: &ReactClientProto) -> Option<u64> {
    match msg {
        ReactClientProto::CreateNode { node_id, .. }
        | ReactClientProto::CreateText { node_id, .. } => Some(*node_id),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draining_takes_a_finite_snapshot() {
        let (client, receiver) = ReactClient::new();
        client.complete();
        let frame = receiver.drain();
        client.complete();
        assert_eq!(frame.len(), 1);
        assert_eq!(receiver.pending_len(), 1);
        assert_eq!(receiver.try_recv(), Some(ReactClientProto::Complete));
    }

    #[test]
    fn reserved_ids_do_not_overlap_native_ids() {
        let (client, _receiver) = ReactClient::new();
        let first = client.reserve_ids(128);
        assert!(client.next_id() >= first + 128);
    }
}
