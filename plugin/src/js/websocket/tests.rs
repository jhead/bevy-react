use std::sync::mpsc::Receiver;
use std::time::Duration;

use boa_engine::{Context, JsValue, Source};
use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpListener;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::handshake::server::{Request, Response};
use tokio_tungstenite::tungstenite::http::header::SEC_WEBSOCKET_PROTOCOL;
use tokio_tungstenite::tungstenite::protocol::{CloseFrame, Message};

use super::WebSocketExtension;
use crate::js::{JsCommand, JsEngineBuilder, JsEngineExtension};

const LIMIT: Duration = Duration::from_secs(5);

struct Harness {
    context: Context,
    receiver: Receiver<JsCommand>,
}

impl Harness {
    fn new() -> Self {
        let mut context = Context::default();
        let engine = JsEngineBuilder::new().build().unwrap();
        WebSocketExtension
            .register(&mut context, engine.client)
            .unwrap();
        Self {
            context,
            receiver: engine.receiver,
        }
    }

    fn eval(&mut self, source: &str) -> JsValue {
        self.context.eval(Source::from_bytes(source)).unwrap()
    }

    async fn event(&mut self) {
        timeout(LIMIT, async {
            loop {
                if let Ok(JsCommand::Execute { source }) = self.receiver.try_recv() {
                    self.eval(&source);
                    return;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("expected WebSocket event");
    }
}

#[tokio::test]
async fn invalid_protocols_and_failed_handshake_leave_no_socket() {
    let mut js = Harness::new();
    for protocols in ["['x', 'x']", "'not valid'", "''"] {
        let script = format!("new WebSocket('ws://localhost/', {protocols})");
        assert!(js.context.eval(Source::from_bytes(&script)).is_err());
    }
    js.eval(
        "const ws = new WebSocket('https://invalid/'); const events = [];
        ws.onerror = () => events.push('error');
        ws.onclose = e => events.push(e.code);",
    );
    js.event().await;
    js.event().await;
    assert!(js.eval("events.join() === 'error,1006' && ws.readyState === 3 && __ws_ready_state(ws._id) === 3").to_boolean());
}

#[tokio::test]
#[allow(clippy::result_large_err)] // Tungstenite requires an HTTP response on rejection.
async fn vite_protocol_unicode_text_and_server_close_round_trip() {
    let mut js = Harness::new();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    js.eval(&format!(
        "const ws = new WebSocket('ws://{}', ['other', 'vite-hmr']);
        let data, closed;
        ws.addEventListener('message', e => data = e.data);
        ws.onclose = e => closed = e;",
        listener.local_addr().unwrap()
    ));
    let (tcp, _) = timeout(LIMIT, listener.accept()).await.unwrap().unwrap();
    let mut server = timeout(
        LIMIT,
        tokio_tungstenite::accept_hdr_async(tcp, |req: &Request, mut response: Response| {
            assert_eq!(req.headers()[SEC_WEBSOCKET_PROTOCOL], "other, vite-hmr");
            response
                .headers_mut()
                .insert(SEC_WEBSOCKET_PROTOCOL, "vite-hmr".parse().unwrap());
            Ok(response)
        }),
    )
    .await
    .unwrap()
    .unwrap();
    js.event().await;
    assert!(
        js.eval("ws.protocol === 'vite-hmr' && ws.readyState === 1")
            .to_boolean()
    );

    let payload = format!(
        "{}🦀\n\0\u{2028}\u{2029}\"); throw new Error('oops'); //",
        "a".repeat(99)
    );
    server
        .send(Message::Text(payload.clone().into()))
        .await
        .unwrap();
    js.event().await;
    assert_eq!(
        js.eval("data").as_string().unwrap().to_std_string_lossy(),
        payload
    );
    server
        .close(Some(CloseFrame {
            code: 4001.into(),
            reason: "bye 🦀".into(),
        }))
        .await
        .unwrap();
    js.event().await;
    assert!(
        js.eval(
            "closed.wasClean && closed.code === 4001 && closed.reason === 'bye 🦀'
        && ws.readyState === 3 && __ws_ready_state(ws._id) === 3"
        )
        .to_boolean()
    );
}

#[tokio::test]
async fn plain_socket_flushes_send_before_client_close() {
    let mut js = Harness::new();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    js.eval(&format!(
        "const ws = new WebSocket('ws://{}');",
        listener.local_addr().unwrap()
    ));
    let (tcp, _) = timeout(LIMIT, listener.accept()).await.unwrap().unwrap();
    let mut server = timeout(LIMIT, tokio_tungstenite::accept_async(tcp))
        .await
        .unwrap()
        .unwrap();
    js.event().await;
    assert!(
        js.context
            .eval(Source::from_bytes("ws.close(1000, '🦀'.repeat(31))"))
            .is_err()
    );
    assert!(
        js.eval("ws.send('ping'); ws.close(3000, 'done'); ws.readyState === 2")
            .to_boolean()
    );
    assert_eq!(
        timeout(LIMIT, server.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap(),
        Message::Text("ping".into())
    );
    assert_eq!(
        timeout(LIMIT, server.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap(),
        Message::Close(Some(CloseFrame {
            code: 3000.into(),
            reason: "done".into()
        }))
    );
    server.flush().await.unwrap();
    js.event().await;
    assert!(
        js.eval("ws.readyState === 3 && __ws_ready_state(ws._id) === 3")
            .to_boolean()
    );
}

#[tokio::test]
async fn dropping_context_aborts_active_connection() {
    let mut js = Harness::new();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    js.eval(&format!(
        "new WebSocket('ws://{}');",
        listener.local_addr().unwrap()
    ));
    let (tcp, _) = timeout(LIMIT, listener.accept()).await.unwrap().unwrap();
    let mut server = timeout(LIMIT, tokio_tungstenite::accept_async(tcp))
        .await
        .unwrap()
        .unwrap();
    js.event().await;
    drop(js);
    assert!(matches!(
        timeout(LIMIT, server.next()).await.unwrap(),
        None | Some(Err(_))
    ));
}

#[tokio::test]
#[allow(clippy::result_large_err)] // Tungstenite requires an HTTP response on rejection.
async fn abrupt_disconnect_and_cancelled_handshake_clear_registry() {
    for handshake_complete in [false, true] {
        let mut js = Harness::new();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        js.eval(&format!(
            "const ws = new WebSocket('ws://{}', 'vite-hmr');
            const events = [];
            ws.onerror = () => events.push('error');
            ws.onclose = e => events.push(e.code);",
            listener.local_addr().unwrap()
        ));
        let (tcp, _) = timeout(LIMIT, listener.accept()).await.unwrap().unwrap();
        if handshake_complete {
            let server = timeout(
                LIMIT,
                tokio_tungstenite::accept_hdr_async(
                    tcp,
                    |req: &Request, mut response: Response| {
                        assert_eq!(req.headers()[SEC_WEBSOCKET_PROTOCOL], "vite-hmr");
                        response
                            .headers_mut()
                            .insert(SEC_WEBSOCKET_PROTOCOL, "vite-hmr".parse().unwrap());
                        Ok(response)
                    },
                ),
            )
            .await
            .unwrap()
            .unwrap();
            js.event().await;
            assert!(js.eval("ws.readyState === 1").to_boolean());
            drop(server);
        } else {
            assert!(js.eval("ws.close(); ws.readyState === 2").to_boolean());
        }
        js.event().await;
        js.event().await;
        assert!(js.eval("events.join() === 'error,1006' && ws.readyState === 3 && __ws_ready_state(ws._id) === 3").to_boolean());
    }
}
