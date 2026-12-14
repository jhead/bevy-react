use std::path::Path;
use std::{fs, io};

use bevy::asset::uuid::Uuid;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;

use crate::react::client::ReactClientReceiver;

/// Marker component for React-managed UI nodes
#[derive(Component)]
pub struct ReactNode {
    pub node_id: u64,
}

/// Desired named bundles from the React `components` prop (e.g. `["Glow"]`).
///
/// Applied by [`crate::react::components_registry::apply_react_bundles`] via
/// [`crate::react::BundleRegistry`].
#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub struct ReactBundleNames(pub Vec<String>);

/// Marker component for React text nodes
#[derive(Component)]
pub struct ReactTextNode;

/// Optional default font for a React root (used when `fontFamily` is unset).
///
/// Attach to the same entity as [`ReactRoot`]. Takes precedence over
/// [`ReactDefaultFont`].
#[derive(Component, Clone, Debug)]
pub struct ReactRootFont(pub Handle<Font>);

/// Optional plugin-wide default font when React text omits `fontFamily`.
///
/// Prefer a full TTF/OTF under your Bevy `assets/` folder. Bevy's built-in
/// default font is a small FiraMono subset and will show tofu (□) for many
/// glyphs (including Unicode minus `−`).
#[derive(Resource, Clone, Default, Debug)]
pub struct ReactDefaultFont(pub Option<Handle<Font>>);

/// Script startup state for a root. Watch changes to present a game-owned fallback.
/// To retry after correcting a script, insert [`ReactDirtyFlag`] on the root.
#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub enum ReactMountStatus {
    /// Waiting for the asset, module import or render request.
    #[default]
    Loading,
    /// The application accepted the render request. Layout can follow on later frames.
    Mounted,
    /// The script, import or root render failed. The message is for diagnostics.
    Failed(String),
}

/// Marker component for the React UI root container
#[derive(Component)]
#[require(ReactMountStatus)]
pub struct ReactRoot {
    pub id: String,
}

impl Default for ReactRoot {
    fn default() -> Self {
        Self::new()
    }
}

impl ReactRoot {
    pub fn new() -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
        }
    }
}

/// Root node and script for a React UI.
///
/// Use [`Self::new`] to include the flag that schedules the initial render.
/// Despawning the root entity also unmounts the corresponding React tree.
#[derive(Bundle)]
pub struct ReactBundle {
    root: ReactRoot,
    root_node: Node,
    source: ReactScriptSource,
    context: ReactContext,
}

impl ReactBundle {
    /// Create a fresh root with its own node map and schedule its first render.
    #[allow(clippy::new_ret_no_self)]
    pub fn new(root_node: Node, source: ReactScriptSource) -> impl Bundle {
        (
            Self {
                root: ReactRoot::new(),
                root_node,
                source,
                context: ReactContext::default(),
            },
            ReactDirtyFlag,
        )
    }
}

/// JavaScript ES module that exports the result of `createBevyApp`.
///
/// The runtime caches modules by name. Give unrelated modules distinct names.
/// Use [`crate::ReactAssetBundle`] when loading a script through Bevy assets.
#[derive(Clone, Debug, Component)]
pub struct ReactScriptSource {
    pub module_name: String,
    pub source_string: String,
}

impl ReactScriptSource {
    /// Use module source already available in memory.
    pub fn from_string(module_name: impl Into<String>, source: impl Into<String>) -> Self {
        Self {
            module_name: module_name.into(),
            source_string: source.into(),
        }
    }

    /// Embed a prebuilt bundle with `include_str!` (or any `&'static str`).
    ///
    /// Prefer [`crate::EmbeddedBundleSource`] when you want a named builder type.
    pub fn from_embedded(module_name: impl Into<String>, source: &'static str) -> Self {
        Self::from_string(module_name, source)
    }

    /// Read a UTF-8 module from a native path, using its canonical path as its name.
    ///
    /// # Errors
    ///
    /// Returns the underlying I/O error if the path cannot be resolved or read.
    pub fn from_path(path: impl AsRef<Path>) -> Result<Self, io::Error> {
        let abs_path = path.as_ref().canonicalize()?;
        let module_name = abs_path.to_string_lossy().into_owned();

        match fs::read_to_string(&abs_path) {
            Ok(content) => Ok(Self::from_string(module_name, content)),
            Err(e) => {
                log::error!(
                    "Failed to load js bundle from {}: {}",
                    abs_path.display(),
                    e
                );
                Err(e)
            }
        }
    }

    /// Pick Vite (debug) vs production source based on `debug_assertions`.
    ///
    /// Both arguments are evaluated. For fallible release loading (e.g. [`Self::from_path`]),
    /// use [`Self::auto_with`] so the release path is not constructed in debug builds.
    ///
    /// # Example
    /// ```
    /// use bevy_react::{EmbeddedBundleSource, ReactScriptSource, ViteDevSource};
    ///
    /// fn source(release_bundle: &'static str) -> ReactScriptSource {
    ///     ReactScriptSource::auto(
    ///         ViteDevSource::default().with_entry_point("src/main.tsx"),
    ///         EmbeddedBundleSource::new("app", release_bundle),
    ///     )
    /// }
    /// ```
    pub fn auto(dev: impl Into<Self>, release: impl Into<Self>) -> Self {
        if cfg!(debug_assertions) {
            let _ = release;
            dev.into()
        } else {
            let _ = dev;
            release.into()
        }
    }

    /// Like [`Self::auto`], but lazily constructs only the selected source.
    pub fn auto_with(dev: impl FnOnce() -> Self, release: impl FnOnce() -> Self) -> Self {
        if cfg!(debug_assertions) {
            dev()
        } else {
            release()
        }
    }

    /// Create a script source for loading from a Vite dev server with HMR support.
    ///
    /// Prefer [`crate::ViteDevSource`] (and [`crate::ViteDevSource::into_bundle`]) for new code.
    pub fn from_vite(entry_point: impl Into<String>, vite_url: Option<&str>) -> Self {
        use crate::react::ViteDevSource;

        let mut source = ViteDevSource::default().with_entry_point(entry_point);
        if let Some(url) = vite_url {
            source = source.with_dev_server_url(url);
        }
        source.into()
    }
}

/// Maps live root IDs to the entities holding each [`ReactContext`].
#[derive(Resource, Default, Clone, Debug)]
pub struct ReactRootMap {
    pub roots: HashMap<String, Entity>,
}

/// Per-root component that maps React node IDs to Bevy entities.
#[derive(Component, Default)]
pub struct ReactContext {
    /// Mapping from React node ID to Bevy Entity
    pub nodes: HashMap<u64, Entity>,
    /// The root container entity
    pub root: Option<Entity>,
}

/// Schedules the root's script for execution on the next update.
#[derive(Component)]
pub struct ReactDirtyFlag;

/// Incoming React mutations consumed by [`crate::process_react_messages`].
#[derive(Resource)]
pub struct ReactMessageReceiver(pub ReactClientReceiver);

/// Marker component for focusable elements (like text inputs)
#[derive(Component)]
pub struct Focusable;

/// Resource tracking which React node currently has keyboard focus
#[derive(Resource, Default)]
pub struct FocusedNode {
    /// The React node ID that has focus (None if nothing focused)
    pub node_id: Option<u64>,
    /// The entity that has focus
    pub entity: Option<Entity>,
    /// React root id for the focused element (cached for keyboard events)
    pub root_id: Option<String>,
}

/// Host-owned interaction style state (hover / pressed / focused / checked + transitions).
///
/// Stored when React style props include nested overrides or a `transition`.
/// Applied each frame by [`crate::apply_interaction_styles`].
#[derive(Component, Clone, Debug)]
pub struct ReactStyleState {
    pub base: crate::react::style::StyleProps,
    pub hover: Option<crate::react::style::StyleProps>,
    pub pressed: Option<crate::react::style::StyleProps>,
    pub focused: Option<crate::react::style::StyleProps>,
    pub checked: Option<crate::react::style::StyleProps>,
    pub transition: crate::react::style::StyleTransitions,
    pub anim: StyleAnimationState,
}

impl ReactStyleState {
    pub fn from_props(props: &crate::react::style::StyleProps) -> Self {
        Self {
            base: props.without_interaction_meta(),
            hover: props.hover.as_ref().map(|h| h.without_interaction_meta()),
            pressed: props.pressed.as_ref().map(|p| p.without_interaction_meta()),
            focused: props.focused.as_ref().map(|f| f.without_interaction_meta()),
            checked: props.checked.as_ref().map(|c| c.without_interaction_meta()),
            transition: props.transition.clone(),
            anim: StyleAnimationState::default(),
        }
    }
}

/// Interaction flags and active animation. Idle nodes skip style resolution.
#[derive(Clone, Debug, Default)]
pub struct StyleAnimationState {
    pub(super) flags: (Interaction, bool, bool, bool),
    pub(super) tween: Option<super::interaction_style::Tween>,
}
