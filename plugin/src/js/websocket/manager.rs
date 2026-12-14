//! Native text WebSockets. Each socket runs as one task on the JS engine's
//! network runtime. Only the context owns the registry and its task handles.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio::task::AbortHandle;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::handshake::client::Request;
use tokio_tungstenite::tungstenite::http::header::SEC_WEBSOCKET_PROTOCOL;
use tokio_tungstenite::tungstenite::protocol::{CloseFrame, Message};

use crate::js::JsEngineClient;

const CONNECTING: u32 = 0;
const OPEN: u32 = 1;
const CLOSING: u32 = 2;
const CLOSED: u32 = 3;
const IO_TIMEOUT: Duration = Duration::from_secs(10);

// Events queued before a context rebuild must never target a new instance.
static NEXT_ID: AtomicU32 = AtomicU32::new(1);

struct Connection {
    sender: mpsc::Sender<Message>,
    task: AbortHandle,
    state: u32,
}

type Connections = Mutex<HashMap<u32, Connection>>;

pub(super) struct WebSocketManager {
    client: JsEngineClient,
    connections: Arc<Connections>,
}

impl Drop for WebSocketManager {
    fn drop(&mut self) {
        // Also cancel pending DNS, handshakes and blocked writes.
        let mut connections = self.connections.lock().unwrap_or_else(|e| e.into_inner());
        for (_, socket) in connections.drain() {
            socket.task.abort();
        }
    }
}

impl WebSocketManager {
    pub(super) fn new(client: JsEngineClient) -> Self {
        Self {
            client,
            connections: Arc::default(),
        }
    }

    pub(super) fn connect(&self, url: String, protocols: String) -> Result<u32, String> {
        let runtime = tokio::runtime::Handle::try_current()
            .map_err(|_| "WebSocket requires an active Tokio runtime")?;
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let (sender, receiver) = mpsc::channel(128);
        let socket = Socket {
            id,
            client: self.client.clone(),
            connections: Arc::downgrade(&self.connections),
        };

        // Hold the lock through insertion, even an immediate failure must
        // remove its own entry before sending the terminal event.
        let mut connections = self.connections.lock().unwrap_or_else(|e| e.into_inner());
        let task = runtime.spawn(async move {
            let result = socket.run(url, protocols, receiver).await;
            socket.finish(result);
        });
        connections.insert(
            id,
            Connection {
                sender,
                task: task.abort_handle(),
                state: CONNECTING,
            },
        );
        Ok(id)
    }

    pub(super) fn send(&self, id: u32, data: String) -> Result<(), &'static str> {
        let connections = self.connections.lock().unwrap_or_else(|e| e.into_inner());
        let connection = connections
            .get(&id)
            .filter(|c| c.state == OPEN)
            .ok_or("WebSocket is not open")?;
        // Reserve the final slot for close(), even under backpressure.
        if connection.sender.capacity() <= 1 {
            return Err("WebSocket send queue is full");
        }
        connection
            .sender
            .try_send(Message::Text(data.into()))
            .map_err(|_| "WebSocket is not open")
    }

    pub(super) fn close(&self, id: u32, code: u32, reason: String) -> Result<(), &'static str> {
        if code != 1000 && !(3000..=4999).contains(&code) {
            return Err("Invalid WebSocket close code");
        }
        if reason.len() > 123 {
            return Err("WebSocket close reason exceeds 123 UTF-8 bytes");
        }
        let mut connections = self.connections.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(socket) = connections.get_mut(&id)
            && socket.state != CLOSING
        {
            socket.state = CLOSING;
            let _ = socket.sender.try_send(Message::Close(Some(CloseFrame {
                code: (code as u16).into(),
                reason: reason.into(),
            })));
        }
        Ok(())
    }

    pub(super) fn ready_state(&self, id: u32) -> u32 {
        let connections = self.connections.lock().unwrap_or_else(|e| e.into_inner());
        connections.get(&id).map_or(CLOSED, |c| c.state)
    }
}

fn request(url: &str, protocols: &str) -> Result<Request, String> {
    let url = url::Url::parse(url).map_err(|e| e.to_string())?;
    if url.scheme() != "ws" || url.fragment().is_some() {
        return Err("Expected a ws:// URL without a fragment".into());
    }
    let mut request = url
        .as_str()
        .into_client_request()
        .map_err(|e| e.to_string())?;
    if !protocols.is_empty() {
        let value = protocols
            .parse()
            .map_err(|_| "Invalid WebSocket protocols")?;
        request.headers_mut().insert(SEC_WEBSOCKET_PROTOCOL, value);
    }
    Ok(request)
}

struct Socket {
    id: u32,
    client: JsEngineClient,
    connections: Weak<Connections>,
}

impl Socket {
    fn dispatch(&self, event: &str, data: Value) {
        // Never interpolate raw peer data into JS or log the payload.
        self.client.execute(format!(
            "__ws_dispatch_event({}, \"{}\", {});",
            self.id, event, data
        ));
    }

    fn mark_open(&self) -> bool {
        let Some(connections) = self.connections.upgrade() else {
            return false;
        };
        let mut connections = connections.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(socket) = connections.get_mut(&self.id)
            && socket.state == CONNECTING
        {
            socket.state = OPEN;
            return true;
        }
        false
    }

    fn finish(&self, result: Result<Option<CloseFrame>, String>) {
        let Some(connections) = self.connections.upgrade() else {
            return;
        };
        if connections
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.id)
            .is_none()
        {
            return;
        }
        let (code, reason, clean) = match result {
            Ok(Some(frame)) => (u16::from(frame.code), frame.reason.to_string(), true),
            Ok(None) => (1005, String::new(), true),
            Err(message) => {
                self.dispatch("error", json!({ "message": message }));
                (1006, String::new(), false)
            }
        };
        self.dispatch(
            "close",
            json!({ "code": code, "reason": reason, "wasClean": clean }),
        );
    }

    async fn run(
        &self,
        url: String,
        protocols: String,
        mut outgoing: mpsc::Receiver<Message>,
    ) -> Result<Option<CloseFrame>, String> {
        let request = request(&url, &protocols)?;
        let (mut stream, response) = tokio::select! {
            _ = outgoing.recv() => return Err("Closed while connecting".into()),
            result = timeout(IO_TIMEOUT, tokio_tungstenite::connect_async(request)) => {
                result.map_err(|_| "WebSocket handshake timed out")?.map_err(|e| e.to_string())?
            }
        };
        if !self.mark_open() {
            return Err("Closed while connecting".into());
        }
        let protocol = response
            .headers()
            .get(SEC_WEBSOCKET_PROTOCOL)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default();
        self.dispatch("open", json!({ "protocol": protocol }));

        loop {
            tokio::select! {
                message = outgoing.recv() => {
                    let message = message.ok_or("WebSocket manager dropped")?;
                    let closing = message.is_close();
                    timeout(IO_TIMEOUT, stream.send(message)).await
                        .map_err(|_| "WebSocket write timed out")?.map_err(|e| e.to_string())?;
                    if closing {
                        return timeout(Duration::from_secs(2), async {
                            while let Some(result) = stream.next().await {
                                if let Message::Close(frame) = result.map_err(|e| e.to_string())? {
                                    return Ok(frame);
                                }
                            }
                            Err("No WebSocket close response".into())
                        }).await.map_err(|_| "WebSocket close timed out")?;
                    }
                }
                incoming = stream.next() => {
                    match incoming.ok_or("Unexpected WebSocket EOF")?.map_err(|e| e.to_string())? {
                        Message::Text(text) => self.dispatch("message", json!({ "data": text.as_str() })),
                        Message::Close(frame) => {
                            // Tungstenite queues the reply when reading the peer's close frame.
                            timeout(IO_TIMEOUT, stream.flush()).await
                                .map_err(|_| "WebSocket close timed out")?.map_err(|e| e.to_string())?;
                            return Ok(frame);
                        }
                        Message::Binary(_) | Message::Ping(_) | Message::Pong(_) | Message::Frame(_) => {}
                    }
                }
            }
        }
    }
}
