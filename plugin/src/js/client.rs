#[cfg(target_arch = "wasm32")]
use std::collections::VecDeque;
#[cfg(target_arch = "wasm32")]
use std::sync::Mutex;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use crate::js::error_report::JsErrorReporter;
use crate::js::{JsCommand, JsEngineExtension};

/// Client handle for communicating with the JS engine.
///
/// On native, wraps an `mpsc::Sender` that dispatches commands to the dedicated JS thread.
/// On WASM, wraps a shared command queue drained synchronously on each `flush_event_loop` call,
/// driven by Bevy's frame update — no dedicated thread, no polling loop.
#[derive(Clone)]
pub struct JsEngineClient {
    pub(crate) stopped: Arc<AtomicBool>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) sender: mpsc::Sender<JsCommand>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) flush_pending: Arc<AtomicBool>,

    /// Key into the thread-local driver registry.
    #[cfg(target_arch = "wasm32")]
    pub(crate) engine_id: u64,

    /// Commands enqueued by Bevy systems (or JS callbacks calling back into Rust).
    /// Drained synchronously on each `flush_event_loop` call.
    /// Kept separate from `context` so that JS-triggered `execute()` calls during
    /// flush don't deadlock — they lock this queue, not the context.
    #[cfg(target_arch = "wasm32")]
    pub(crate) queue: Arc<Mutex<VecDeque<JsCommand>>>,

    /// Shared sink for console / uncaught / script errors (polled into Bevy).
    pub(crate) reporter: JsErrorReporter,
}

impl JsEngineClient {
    /// Access the shared error reporter (console, rejections, script/module failures).
    pub fn error_reporter(&self) -> &JsErrorReporter {
        &self.reporter
    }

    /// Flush the JS event loop — called every Bevy frame by `tick_js_engine`.
    ///
    /// On native, signals the JS thread to run Boa's job queue.
    /// On WASM, drains the command queue and runs a budgeted job pump (promises,
    /// due timers, host futures) without blocking.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn flush_event_loop(&self) {
        // A busy worker only needs one wakeup, even if many frames elapsed.
        if self.flush_pending.swap(true, Ordering::AcqRel) {
            return;
        }
        self.submit(JsCommand::FlushEventLoop);
    }

    #[cfg(target_arch = "wasm32")]
    pub fn flush_event_loop(&self) {
        super::engine_wasm::pump(self);
    }

    fn submit(&self, command: JsCommand) {
        if self.stopped.load(Ordering::Acquire) {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.sender.send(command).is_err() && !self.stopped.load(Ordering::Acquire) {
            log::error!("JavaScript worker disconnected");
        }
        #[cfg(target_arch = "wasm32")]
        if let Ok(mut queue) = self.queue.lock()
            && !self.stopped.load(Ordering::Acquire)
        {
            queue.push_back(command);
        }
    }

    /// Load an ES module by name and source.
    pub fn load_esm_module(&self, name: impl Into<String>, source: impl Into<String>) {
        self.submit(JsCommand::LoadEsmModule {
            name: name.into(),
            source: source.into(),
        });
    }

    /// Drop all cached ESM modules so the next import re-fetches / re-parses.
    pub fn clear_esm_module_cache(&self) {
        self.submit(JsCommand::ClearEsmModuleCache);
    }

    /// Keep the Vite client alive so each reload shares the same socket.
    pub(crate) fn reload_vite_modules(&self) {
        self.submit(JsCommand::ReloadViteModules);
    }

    /// Execute a JS script.
    pub fn execute(&self, source: impl Into<String>) {
        self.submit(JsCommand::Execute {
            source: source.into(),
        });
    }

    /// Register an extension with the JS engine.
    pub fn register_extension(&self, extension: Arc<Box<dyn JsEngineExtension>>) {
        self.submit(JsCommand::RegisterExtension { extension });
    }

    /// Stop this engine once. Late commands from all handles are discarded.
    pub fn shutdown(&self) {
        if self.stopped.swap(true, Ordering::AcqRel) {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = self.sender.send(JsCommand::Shutdown);
        }
        #[cfg(target_arch = "wasm32")]
        {
            super::engine_wasm::stop(self.engine_id);
            if let Ok(mut q) = self.queue.lock() {
                q.clear();
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub(super) mod wasm {
    use super::JsEngineClient;
    use crate::js::JsCommand;
    use crate::js::error_report::{JsErrorSource, format_js_error};
    use crate::js::esm::FetchModuleLoader;
    use boa_engine::{Context, Module, Source};

    /// Process a single command against the Boa context.
    ///
    /// Called with the command queue lock released, so that
    /// any `client.execute()` calls triggered by JS code enqueue into the queue
    /// without deadlocking — they'll be picked up on the next frame.
    pub(crate) fn process_command(context: &mut Context, cmd: JsCommand, client: &JsEngineClient) {
        match cmd {
            JsCommand::Execute { source } => {
                log::trace!("Executing script ({} bytes)...", source.len());
                let src = Source::from_bytes(source.as_bytes());
                if let Err(e) = context.eval(src) {
                    let (message, stack) = format_js_error(&e, context);
                    client
                        .reporter
                        .report_message(JsErrorSource::Script, message, stack);
                }
            }
            JsCommand::LoadEsmModule { name, source } => {
                // A failed replacement must never import a stale copy by name.
                if let Some(loader) = context.downcast_module_loader::<FetchModuleLoader>() {
                    loader.remove(&name);
                }
                log::info!("Loading ES module {name} ({} bytes)...", source.len());
                let src = Source::from_bytes(source.as_bytes());
                match Module::parse(src, None, context) {
                    Ok(module) => {
                        let _promise = module.load_link_evaluate(context);
                        if let Some(loader) = context.downcast_module_loader::<FetchModuleLoader>()
                        {
                            log::info!("Registering ESM module: {name}");
                            loader.insert(name, module);
                        }
                    }
                    Err(e) => {
                        let (message, stack) = format_js_error(&e, context);
                        client.reporter.report_message(
                            JsErrorSource::ModuleLoad,
                            format!("Failed to parse ESM module {name}: {message}"),
                            stack,
                        );
                    }
                }
            }
            JsCommand::ClearEsmModuleCache | JsCommand::ReloadViteModules => {
                if let Some(loader) = context.downcast_module_loader::<FetchModuleLoader>() {
                    loader.clear(matches!(cmd, JsCommand::ReloadViteModules));
                }
            }
            JsCommand::RegisterExtension { extension } => {
                if let Err(e) = extension.register(context, client.clone()) {
                    log::error!("Failed to register extension: {e:?}");
                }
            }
            JsCommand::FlushEventLoop | JsCommand::Shutdown => {}
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    #[test]
    fn shutdown_discards_late_frames_and_commands_on_all_handles() {
        let engine = crate::js::JsEngineBuilder::new().build().unwrap();
        let other = engine.client.clone();
        engine.client.shutdown();
        other.flush_event_loop();
        other.execute("throw new Error()");
        other.shutdown();
        assert!(matches!(
            engine.receiver.try_recv(),
            Ok(JsCommand::Shutdown)
        ));
        assert!(engine.receiver.try_recv().is_err());
    }
}
