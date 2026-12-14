//! Execute the frame pump in real WebAssembly with wasm-bindgen-test's Node runner.
#![cfg(target_arch = "wasm32")]

use bevy_react::js::{JsEngineBuilder, JsEngineClient, JsEngineExtension};
use boa_engine::{Context, JsError, JsString, JsValue, NativeFunction};
use boa_gc::{Finalize, Trace};
use wasm_bindgen_test::wasm_bindgen_test;

struct StopExtension;

#[derive(Trace, Finalize)]
struct HostClient(#[unsafe_ignore_trace] JsEngineClient);

impl JsEngineExtension for StopExtension {
    fn register(&self, ctx: &mut Context, client: JsEngineClient) -> Result<(), JsError> {
        ctx.register_global_builtin_callable(
            JsString::from("stopFromHost"),
            0,
            NativeFunction::from_copy_closure_with_captures(
                |_, _, client: &HostClient, _| {
                    client.0.shutdown();
                    Ok(JsValue::undefined())
                },
                HostClient(client),
            ),
        )?;
        Ok(())
    }
}

#[wasm_bindgen_test]
fn frame_timers_and_shutdown_from_a_callback() {
    let first = JsEngineBuilder::new()
        .with_extension(StopExtension)
        .build()
        .unwrap()
        .start()
        .unwrap();
    let second = JsEngineBuilder::new().build().unwrap().start().unwrap();
    // Control the browser-side clock read by WasmClock, independently of Boa.
    js_sys::eval("globalThis.origNow = Date.now; Date.now = () => 1000").unwrap();
    first.execute(
        "
        let order = '';
        Promise.resolve().then(() => order += 'p');
        setTimeout(() => order += 'a', 10);
        const id = setTimeout(() => order += 'b', 10);
        clearTimeout(id);
        setTimeout(() => __react_report_error(order + 'c'), 10);
    ",
    );
    first.flush_event_loop();
    assert!(first.error_reporter().take().is_none());
    js_sys::eval("Date.now = () => 1010").unwrap();
    first.flush_event_loop();
    js_sys::eval("Date.now = globalThis.origNow; delete globalThis.origNow").unwrap();
    assert_eq!(first.error_reporter().take().unwrap().message, "pac");

    first.execute("setTimeout(stopFromHost, 0)");
    first.execute("__react_report_error('ran after shutdown')");
    first.flush_event_loop();
    first.shutdown();
    assert!(first.error_reporter().take().is_none());
    second.execute("__react_report_error('alive')");
    second.flush_event_loop();
    assert_eq!(second.error_reporter().take().unwrap().message, "alive");
    second.shutdown();
}
