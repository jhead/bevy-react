use std::rc::Rc;
use std::sync::Arc;

#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc::{self, Receiver};
#[cfg(target_arch = "wasm32")]
use std::{collections::VecDeque, sync::Mutex};

use boa_engine::{Context, JsError};
#[cfg(feature = "fetch")]
use boa_runtime::extensions::FetchExtension;
use boa_runtime::extensions::{ConsoleExtension, MicrotaskExtension, TimeoutExtension};

/// WASM-compatible clock for Boa — uses js_sys::Date::now() instead of
/// std::time::SystemTime::now(), which panics on wasm32-unknown-unknown.
#[cfg(target_arch = "wasm32")]
struct WasmClock;

#[cfg(target_arch = "wasm32")]
impl boa_engine::context::time::Clock for WasmClock {
    fn now(&self) -> boa_engine::context::time::JsInstant {
        let millis = js_sys::Date::now() as u64;
        boa_engine::context::time::JsInstant::new(
            millis / 1000,
            ((millis % 1000) * 1_000_000) as u32,
        )
    }
}

#[cfg(not(target_arch = "wasm32"))]
use crate::js::JsCommand;
use crate::js::console_log::RustLogLogger;
use crate::js::error_report::{JsErrorReporter, register_report_error};
#[cfg(feature = "fetch")]
use crate::js::fetch_api::ReqwestFetcher;
use crate::js::host_hooks::LoggingHostHooks;
use crate::js::{JsEngine, JsEngineClient, esm::FetchModuleLoader};

pub struct JsEngineBuilder {
    extensions: Vec<Box<dyn JsEngineExtension>>,
    client: JsEngineClient,
    #[cfg(not(target_arch = "wasm32"))]
    receiver: Receiver<JsCommand>,
}

impl Default for JsEngineBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl JsEngineBuilder {
    pub fn new() -> Self {
        let reporter = JsErrorReporter::default();

        #[cfg(not(target_arch = "wasm32"))]
        let (sender, receiver) = mpsc::channel::<JsCommand>();

        JsEngineBuilder {
            extensions: vec![],
            client: JsEngineClient {
                stopped: Default::default(),
                #[cfg(not(target_arch = "wasm32"))]
                sender,
                #[cfg(not(target_arch = "wasm32"))]
                flush_pending: Default::default(),
                // The WASM driver stays on the thread that started it.
                #[cfg(target_arch = "wasm32")]
                engine_id: super::engine_wasm::next_id(),
                // WASM: command queue instead of an mpsc channel.
                #[cfg(target_arch = "wasm32")]
                queue: Arc::new(Mutex::new(VecDeque::new())),
                reporter,
            },
            #[cfg(not(target_arch = "wasm32"))]
            receiver,
        }
    }

    pub fn with_extension(mut self, extension: impl JsEngineExtension) -> Self {
        self.extensions.push(Box::new(extension));
        self
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn build(self) -> Result<JsEngine, JsError> {
        let client = self.client.clone();
        let extensions: Arc<Vec<Box<dyn JsEngineExtension>>> = Arc::new(self.extensions);
        let reporter = client.reporter.clone();

        Ok(JsEngine {
            client: self.client,
            context_builder: Box::new(move || {
                build_context(extensions.as_slice(), client.clone(), reporter.clone())
            }),
            receiver: self.receiver,
        })
    }

    #[cfg(target_arch = "wasm32")]
    pub fn build(self) -> Result<JsEngine, JsError> {
        // Build and register extensions synchronously — the client's queue is available
        // for any extension that enqueues commands during registration; they'll be
        // processed on the first flush_event_loop call after start().
        let context = build_context(
            self.extensions.as_slice(),
            self.client.clone(),
            self.client.reporter.clone(),
        )?;

        Ok(JsEngine {
            client: self.client,
            context,
        })
    }
}

pub trait JsEngineExtension: Send + Sync + 'static {
    fn register(&self, context: &mut Context, client: JsEngineClient) -> Result<(), JsError>;
}

pub(crate) fn build_context(
    extensions: &[Box<dyn JsEngineExtension>],
    client: JsEngineClient,
    reporter: JsErrorReporter,
) -> Result<Context, JsError> {
    let host_hooks = Rc::new(LoggingHostHooks {
        reporter: reporter.clone(),
    });

    let context_builder = Context::builder()
        .module_loader(Rc::new(FetchModuleLoader::new()))
        .job_executor(Rc::new(super::jobs::FrameJobs::default()))
        .host_hooks(host_hooks);
    #[cfg(target_arch = "wasm32")]
    let context_builder = context_builder.clock(Rc::new(WasmClock));

    let mut context = context_builder.build()?;

    boa_runtime::register(
        (
            ConsoleExtension(RustLogLogger::new(reporter.clone())),
            TimeoutExtension {},
            MicrotaskExtension {},
        ),
        None,
        &mut context,
    )?;

    register_report_error(&mut context, reporter)?;

    #[cfg(feature = "fetch")]
    {
        use boa_runtime::extensions::RuntimeExtension;
        FetchExtension(ReqwestFetcher::new()).register(None, &mut context)?;
    }

    for extension in extensions {
        extension.register(&mut context, client.clone())?;
    }

    Ok(context)
}
