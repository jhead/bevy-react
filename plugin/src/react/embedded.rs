//! Compile-time embedded JS bundles via `include_str!`.

use crate::react::ReactScriptSource;

/// A prebuilt ESM bundle embedded into the binary at compile time.
///
/// Build a single ES module, then pass `include_str!("../ui/dist/app.js")`
/// to [`Self::new`]. Rust resolves the path relative to the source file at
/// compile time.
///
/// ```
/// use bevy::prelude::*;
/// use bevy_react::{EmbeddedBundleSource, ReactBundle};
///
/// fn hud_bundle(bundle: &'static str) -> impl Bundle {
///     let source = EmbeddedBundleSource::new("hud", bundle);
///     ReactBundle::new(Node::default(), source.into())
/// }
/// ```
#[derive(Clone, Debug)]
pub struct EmbeddedBundleSource {
    pub module_name: String,
    pub source: &'static str,
}

impl EmbeddedBundleSource {
    /// Give the embedded module a unique name in the runtime cache.
    pub fn new(module_name: impl Into<String>, source: &'static str) -> Self {
        Self {
            module_name: module_name.into(),
            source,
        }
    }

    pub fn with_module_name(mut self, module_name: impl Into<String>) -> Self {
        self.module_name = module_name.into();
        self
    }
}

impl From<EmbeddedBundleSource> for ReactScriptSource {
    fn from(value: EmbeddedBundleSource) -> Self {
        ReactScriptSource::from_string(value.module_name, value.source)
    }
}
