use boa_engine::{
    Context, JsData, JsError, JsResult, JsString, JsValue, NativeFunction, Source, js_error,
};
use boa_gc::{Finalize, Trace};

use super::manager::WebSocketManager;
use crate::js::{JsEngineClient, JsEngineExtension};

/// Native text WebSocket support for local Vite HMR and developer tools.
///
/// Supports `ws://` and string or array subprotocols. Binary frames are ignored.
/// Connections terminate when the engine drops or replaces the Boa context.
pub struct WebSocketExtension;

// Host-only data. The manager holds no Boa objects or garbage-collected references.
#[derive(Trace, Finalize, JsData)]
struct Sockets(#[unsafe_ignore_trace] WebSocketManager);

fn manager(context: &Context) -> JsResult<&WebSocketManager> {
    context
        .get_data::<Sockets>()
        .map(|s| &s.0)
        .ok_or_else(|| js_error!(Error: "WebSocket extension is unavailable"))
}

fn string(value: Option<&JsValue>) -> String {
    value
        .and_then(JsValue::as_string)
        .map(|s| s.to_std_string_lossy())
        .unwrap_or_default()
}

impl JsEngineExtension for WebSocketExtension {
    fn register(&self, context: &mut Context, client: JsEngineClient) -> Result<(), JsError> {
        context.insert_data(Sockets(WebSocketManager::new(client)));
        context.register_global_builtin_callable(
            JsString::from("__ws_connect"),
            2,
            NativeFunction::from_fn_ptr(|_, args, ctx| {
                let id = manager(ctx)?
                    .connect(string(args.first()), string(args.get(1)))
                    .map_err(|e| js_error!(Error: "{}", e))?;
                Ok(JsValue::from(id))
            }),
        )?;
        context.register_global_builtin_callable(
            JsString::from("__ws_send"),
            2,
            NativeFunction::from_fn_ptr(|_, args, ctx| {
                let id = args
                    .first()
                    .and_then(JsValue::as_number)
                    .unwrap_or_default() as u32;
                manager(ctx)?
                    .send(id, string(args.get(1)))
                    .map_err(|e| js_error!(Error: "{}", e))?;
                Ok(JsValue::undefined())
            }),
        )?;
        context.register_global_builtin_callable(
            JsString::from("__ws_close"),
            3,
            NativeFunction::from_fn_ptr(|_, args, ctx| {
                let id = args
                    .first()
                    .and_then(JsValue::as_number)
                    .unwrap_or_default() as u32;
                let code = args.get(1).and_then(JsValue::as_number).unwrap_or_default() as u32;
                manager(ctx)?
                    .close(id, code, string(args.get(2)))
                    .map_err(|e| js_error!(TypeError: "{}", e))?;
                Ok(JsValue::undefined())
            }),
        )?;
        context.register_global_builtin_callable(
            JsString::from("__ws_ready_state"),
            1,
            NativeFunction::from_fn_ptr(|_, args, ctx| {
                let id = args
                    .first()
                    .and_then(JsValue::as_number)
                    .unwrap_or_default() as u32;
                Ok(JsValue::from(manager(ctx)?.ready_state(id)))
            }),
        )?;
        context.eval(Source::from_bytes(include_str!("websocket.js")))?;
        Ok(())
    }
}
