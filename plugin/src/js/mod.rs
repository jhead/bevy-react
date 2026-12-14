//! JavaScript Engine Module
//!
//! A pure Boa JS engine wrapper with RPC interface.
//! No Bevy dependencies - this can be used standalone.

mod builder;
mod client;
mod console_log;
#[cfg(not(target_arch = "wasm32"))]
mod engine;
#[cfg(target_arch = "wasm32")]
mod engine_wasm;
mod error_report;
mod esm;
#[cfg(feature = "fetch")]
mod fetch_api;
mod host_hooks;
mod jobs;
mod sourcemap_enrich;
#[cfg(all(feature = "websocket", not(target_arch = "wasm32")))]
mod websocket;

pub use builder::{JsEngineBuilder, JsEngineExtension};
pub use client::JsEngineClient;
#[cfg(not(target_arch = "wasm32"))]
pub use engine::{JsCommand, JsEngine};
#[cfg(target_arch = "wasm32")]
pub use engine_wasm::{JsCommand, JsEngine};
pub use error_report::{JsErrorRecord, JsErrorReporter, JsErrorSource};
#[cfg(all(feature = "websocket", not(target_arch = "wasm32")))]
pub use websocket::*;
