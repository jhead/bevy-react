//! JavaScript Engine for WASM
//!
//! WASM-compatible engine that runs synchronously on the main thread.
//! No dedicated thread, no polling loop — driven entirely by Bevy's frame
//! update calling `client.flush_event_loop()` each tick via `tick_js_engine`.
//!
//! The design collapses the native two-thread channel model into single-threaded
//! shared state: the command queue (`Arc<Mutex<VecDeque<JsCommand>>>`) plays the
//! role the channel played on native, and the Bevy frame tick drives execution
//! instead of a blocking `receiver.recv()` loop.
//!
//! Async JS (promises, `setTimeout`, dynamic `import`) is advanced by the
//! budgeted `FrameJobExecutor` installed on the Boa context — each frame pumps
//! ready jobs without `block_on`.

use boa_engine::{Context, JsError};
use std::sync::Arc;

use crate::js::JsEngineClient;
use crate::js::builder::JsEngineExtension;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

type Driver = Box<dyn FnMut(JsCommand)>;

thread_local! {
    // An empty slot marks an active pump. Removing the slot during a host
    // callback stops that pump without borrowing the running driver again.
    static DRIVERS: RefCell<HashMap<u64, Option<Driver>>> = RefCell::default();
}

pub(super) fn next_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

pub(super) fn pump(client: &JsEngineClient) {
    let id = client.engine_id;
    let slot = DRIVERS.with_borrow_mut(|drivers| drivers.get_mut(&id).map(Option::take));
    if matches!(slot, Some(None)) {
        // A nested flush must leave queued commands for the next frame.
        return;
    }
    let commands = {
        let mut queue = client.queue.lock().unwrap_or_else(|err| err.into_inner());
        std::mem::take(&mut *queue)
    };
    let Some(Some(mut driver)) = slot else {
        return; // Discard commands submitted after shutdown.
    };

    // Host callbacks can start, flush or stop engines. Never hold a registry
    // borrow or the queue lock while executing JavaScript.
    for command in commands.into_iter().chain([JsCommand::FlushEventLoop]) {
        driver(command);
        if !DRIVERS.with_borrow(|drivers| drivers.contains_key(&id)) {
            return;
        }
    }
    DRIVERS.with_borrow_mut(|drivers| drivers.insert(id, Some(driver)));
}

pub(super) fn stop(id: u64) {
    // Drop the driver, including pending futures, outside the registry borrow.
    DRIVERS.with_borrow_mut(|drivers| drivers.remove(&id));
}

/// Commands that can be sent to the JS engine.
pub enum JsCommand {
    LoadEsmModule {
        name: String,
        source: String,
    },
    ClearEsmModuleCache,
    ReloadViteModules,
    Execute {
        source: String,
    },
    RegisterExtension {
        extension: Arc<Box<dyn JsEngineExtension>>,
    },
    FlushEventLoop,
    Shutdown,
}

/// JavaScript engine (WASM, main-thread execution).
pub struct JsEngine {
    pub(crate) client: JsEngineClient,
    pub(crate) context: Context,
}

impl JsEngine {
    /// Initialize the engine and return the client handle.
    ///
    /// Owns the Boa context on the browser thread. Only the command queue
    /// and driver ID travel with a client.
    pub fn start(self) -> Result<JsEngineClient, JsError> {
        let client = self.client.clone();
        let driver = super::jobs::driver(self.context, client.clone(), move |ctx, cmd| {
            super::client::wasm::process_command(ctx, cmd, &client);
        });
        DRIVERS.with_borrow_mut(|drivers| {
            drivers.insert(self.client.engine_id, Some(Box::new(driver)));
        });
        Ok(self.client)
    }
}
