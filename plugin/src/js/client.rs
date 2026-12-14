#[cfg(target_arch = "wasm32")]
use std::collections::VecDeque;
use std::sync::Arc;
#[cfg(target_arch = "wasm32")]
use std::sync::Mutex;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc;

use crate::js::error_report::JsErrorReporter;
use crate::js::{JsCommand, JsEngineExtension};

/// Client handle for communicating with the JS engine.
///
/// On native, wraps an `mpsc::Sender` that dispatches commands to the dedicated JS thread.
/// On WASM, wraps a shared command queue drained synchronously on each `flush_event_loop` call,
/// driven by Bevy's frame update — no dedicated thread, no polling loop.
#[derive(Clone)]
pub struct JsEngineClient {
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) sender: mpsc::Sender<JsCommand>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) flush_pending: Arc<std::sync::atomic::AtomicBool>,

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
        if self
            .flush_pending
            .swap(true, std::sync::atomic::Ordering::AcqRel)
        {
            return;
        }
        if let Err(e) = self.sender.send(JsCommand::FlushEventLoop) {
            log::warn!("Failed to send flush event loop command: {e}");
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub fn flush_event_loop(&self) {
        super::engine_wasm::pump(self);
    }

    /// Load an ES module by name and source.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn load_esm_module(&self, name: impl Into<String>, source: impl Into<String>) {
        if let Err(e) = self.sender.send(JsCommand::LoadEsmModule {
            name: name.into(),
            source: source.into(),
        }) {
            log::error!("Failed to send load ESM module command: {e}");
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub fn load_esm_module(&self, name: impl Into<String>, source: impl Into<String>) {
        let Ok(mut q) = self.queue.lock() else {
            log::error!("JS command queue mutex poisoned during load_esm_module");
            return;
        };
        q.push_back(JsCommand::LoadEsmModule {
            name: name.into(),
            source: source.into(),
        });
    }

    /// Drop all cached ESM modules so the next import re-fetches / re-parses.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn clear_esm_module_cache(&self) {
        if let Err(e) = self.sender.send(JsCommand::ClearEsmModuleCache) {
            log::error!("Failed to send clear ESM module cache command: {e}");
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub fn clear_esm_module_cache(&self) {
        let Ok(mut q) = self.queue.lock() else {
            log::error!("JS command queue mutex poisoned during clear_esm_module_cache");
            return;
        };
        q.push_back(JsCommand::ClearEsmModuleCache);
    }

    /// Keep the Vite client alive so each reload shares the same socket.
    pub(crate) fn reload_vite_modules(&self) {
        #[cfg(not(target_arch = "wasm32"))]
        let _ = self.sender.send(JsCommand::ReloadViteModules);
        #[cfg(target_arch = "wasm32")]
        if let Ok(mut queue) = self.queue.lock() {
            queue.push_back(JsCommand::ReloadViteModules);
        }
    }

    /// Execute a JS script.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn execute(&self, source: impl Into<String>) {
        if let Err(e) = self.sender.send(JsCommand::Execute {
            source: source.into(),
        }) {
            log::error!("Failed to send execute command: {e}");
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub fn execute(&self, source: impl Into<String>) {
        let Ok(mut q) = self.queue.lock() else {
            log::error!("JS command queue mutex poisoned during execute");
            return;
        };
        q.push_back(JsCommand::Execute {
            source: source.into(),
        });
    }

    /// Register an extension with the JS engine.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn register_extension(&self, extension: Arc<Box<dyn JsEngineExtension>>) {
        if let Err(e) = self.sender.send(JsCommand::RegisterExtension { extension }) {
            log::error!("Failed to send register extension command: {e}");
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub fn register_extension(&self, extension: Arc<Box<dyn JsEngineExtension>>) {
        let Ok(mut q) = self.queue.lock() else {
            log::error!("JS command queue mutex poisoned during register_extension");
            return;
        };
        q.push_back(JsCommand::RegisterExtension { extension });
    }

    /// Shutdown the JS engine.
    pub fn shutdown(&self) {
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
