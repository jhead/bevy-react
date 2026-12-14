//! JavaScript Engine (native)
//!
//! Manages the Boa JavaScript runtime on a dedicated worker thread.
//! Commands arrive via an `mpsc` channel; the thread blocks on `recv()` between frames.
//! The two-thread design allows Boa closures to capture `JsEngineClient` (an `mpsc::Sender`)
//! and synchronously request data from Bevy without needing globals or unsafe statics.
//!
//! Panics inside the JS loop rebuild the Boa context and re-register extensions when
//! reasonable (channel still open, not shutting down).

use boa_engine::{Context, JsError, Module, Source};
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::thread;

use crate::js::JsEngineClient;
use crate::js::builder::JsEngineExtension;
use crate::js::error_report::{JsErrorSource, format_js_error};
use crate::js::esm::FetchModuleLoader;

/// Commands that can be sent to the JS engine thread.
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

enum LoopExit {
    Shutdown,
    ChannelClosed,
}

/// JavaScript engine with a dedicated worker thread.
pub struct JsEngine {
    pub(crate) client: JsEngineClient,
    /// Rebuildable context factory — invoked on start and after panic recovery.
    pub(crate) context_builder: Box<dyn Fn() -> Result<Context, JsError> + Send + Sync>,
    pub(crate) receiver: Receiver<JsCommand>,
}

impl JsEngine {
    /// Spawn the JS engine thread and return the client handle.
    ///
    /// The worker restarts the Boa context if the command loop panics, re-applying
    /// any extensions registered via [`JsCommand::RegisterExtension`].
    pub fn start(self) -> Result<JsEngineClient, JsError> {
        let client_handle = self.client.clone();
        let client = self.client.clone();
        let reporter = client.reporter.clone();

        thread::Builder::new()
            .name("bevy-react-js".into())
            .spawn(move || {
                #[cfg(any(feature = "fetch", feature = "websocket"))]
                let runtime = match tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(1)
                    .enable_all()
                    .build()
                {
                    Ok(rt) => rt,
                    Err(err) => {
                        reporter.report_message(
                            JsErrorSource::Panic,
                            format!("Could not start network runtime: {err}"),
                            None,
                        );
                        return;
                    }
                };
                #[cfg(any(feature = "fetch", feature = "websocket"))]
                let _runtime_guard = runtime.enter();
                let mut registered_extensions: Vec<Arc<Box<dyn JsEngineExtension>>> = Vec::new();
                // generation 0 is the initial start; bump before each rebuild after panic
                let mut started = false;

                loop {
                    if started {
                        reporter.bump_generation();
                        log::warn!(
                            "Restarting JS engine context (generation {})",
                            reporter.generation()
                        );
                    }
                    started = true;

                    let context =
                        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            (self.context_builder)()
                        })) {
                            Ok(Ok(ctx)) => ctx,
                            Ok(Err(e)) => {
                                reporter.report_message(
                                    JsErrorSource::Panic,
                                    format!("Failed to build JS context: {e:?}"),
                                    None,
                                );
                                break;
                            }
                            Err(panic) => {
                                reporter.report_message(
                                    JsErrorSource::Panic,
                                    format!("JS context builder panicked: {panic:?}"),
                                    None,
                                );
                                // A persistent initialization error must not spin the CPU.
                                break;
                            }
                        };

                    let mut context = context;
                    for ext in &registered_extensions {
                        if let Err(e) = ext.register(&mut context, client.clone()) {
                            log::error!("Failed to re-register extension after restart: {e:?}");
                        }
                    }

                    let exit = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        run_js_loop(context, &self.receiver, &client, &mut registered_extensions)
                    }));

                    match exit {
                        Ok(LoopExit::Shutdown) | Ok(LoopExit::ChannelClosed) => break,
                        Err(panic) => {
                            reporter.report_message(
                                JsErrorSource::Panic,
                                format!("JS engine panicked: {panic:?}"),
                                None,
                            );
                            // Rebuild context and continue serving the same channel.
                            continue;
                        }
                    }
                }

                log::info!("JS engine thread stopped");
            })
            .map_err(|e| {
                boa_engine::JsNativeError::error()
                    .with_message(format!("Failed to start JS worker: {e}"))
            })?;
        Ok(client_handle)
    }
}

/// Main loop for the JS engine thread — blocks on `recv()` between commands.
fn run_js_loop(
    context: Context,
    receiver: &Receiver<JsCommand>,
    client: &JsEngineClient,
    registered_extensions: &mut Vec<Arc<Box<dyn JsEngineExtension>>>,
) -> LoopExit {
    log::info!("JS runtime initialized");
    let mut dispatch = super::jobs::driver(context, client.clone(), |ctx, cmd| {
        process_js_command(ctx, cmd, client, registered_extensions);
    });

    loop {
        match receiver.recv() {
            Ok(JsCommand::Shutdown) => return LoopExit::Shutdown,
            Ok(cmd) => dispatch(cmd),
            Err(e) => {
                log::error!("JS engine channel error: {e}");
                return LoopExit::ChannelClosed;
            }
        }
    }
}

fn process_js_command(
    context: &mut Context,
    cmd: JsCommand,
    client: &JsEngineClient,
    registered_extensions: &mut Vec<Arc<Box<dyn JsEngineExtension>>>,
) {
    match cmd {
        JsCommand::Execute { source } => {
            log::trace!("Executing script ({} bytes)...", source.len());
            let source = Source::from_bytes(source.as_bytes());
            if let Err(e) = context.eval(source) {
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
            let source = Source::from_bytes(source.as_bytes());
            match Module::parse(source, None, context) {
                Ok(module) => {
                    let _promise = module.load_link_evaluate(context);
                    if let Some(loader) = context.downcast_module_loader::<FetchModuleLoader>() {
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
            } else {
                registered_extensions.push(extension);
            }
        }
        JsCommand::FlushEventLoop => client
            .flush_pending
            .store(false, std::sync::atomic::Ordering::Release),
        JsCommand::Shutdown => {
            log::info!("JS engine shutting down");
        }
    }
}
