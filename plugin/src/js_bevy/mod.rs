//! JavaScript Bevy Plugin
//!
//! Provides Bevy integration for the JavaScript engine.
//! This plugin manages the JS engine lifecycle and exposes it as Bevy resources.
//!
//! Includes a built-in in-game error overlay that reads [`JsRuntimeError`].

#[cfg(any(debug_assertions, feature = "error-overlay"))]
mod error_overlay;
mod plugin;

pub(crate) use plugin::JsRuntimeErrorSyncSet;
pub use plugin::{
    JsClientResource, JsEngineExtensionComponent, JsExtensionsReady, JsPlugin, JsRuntimeError,
};

// Re-export core JS types for convenience
pub use crate::js::{
    JsCommand, JsEngine, JsEngineClient, JsErrorRecord, JsErrorReporter, JsErrorSource,
};
