use boa_engine::module::ModuleLoader;
use boa_engine::{Context, JsNativeError, JsObject, JsString, Module};

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

pub(crate) struct FetchModuleLoader {
    local_modules: RefCell<HashMap<String, Module>>,
    #[cfg(feature = "fetch")]
    generation: std::cell::Cell<u64>,
}

impl FetchModuleLoader {
    pub(crate) fn new() -> Self {
        Self {
            local_modules: RefCell::new(HashMap::new()),
            #[cfg(feature = "fetch")]
            generation: Default::default(),
        }
    }

    pub fn remove(&self, name: &str) {
        self.local_modules.borrow_mut().remove(name);
    }

    pub fn insert(&self, specifier: impl Into<String>, module: Module) {
        let specifier = specifier.into();
        self.local_modules
            .borrow_mut()
            .insert(specifier.clone(), module);
        log::info!("Cached local module: {}", specifier);
    }

    /// Preserve Vite's own connection and heartbeat across application reloads.
    pub fn clear(&self, keep_vite_client: bool) {
        #[cfg(feature = "fetch")]
        self.generation.set(self.generation.get().wrapping_add(1));
        let mut cache = self.local_modules.borrow_mut();
        let count = cache.len();
        cache.retain(|key, _| {
            keep_vite_client
                && url::Url::parse(key).is_ok_and(|url| url.path().ends_with("/@vite/client"))
        });
        log::debug!("Evicted {} ESM modules", count - cache.len());
    }
}

impl ModuleLoader for FetchModuleLoader {
    fn init_import_meta(
        self: Rc<Self>,
        import_meta: &JsObject,
        module: &Module,
        context: &mut Context,
    ) {
        log::info!("Initializing import meta");

        let Some(module_path) = module.path().map(|path| path.to_string_lossy().to_string()) else {
            log::warn!("Module path is None while initializing import_meta");
            return;
        };

        // Set import_meta.url = module.path
        if let Err(e) = import_meta.set(
            JsString::from("url"),
            JsString::from(module_path),
            false,
            context,
        ) {
            log::warn!("Failed to set 'url' in import_meta: {:?}", e);
        }
    }

    async fn load_imported_module(
        self: std::rc::Rc<Self>,
        referrer: boa_engine::module::Referrer,
        specifier: boa_engine::JsString,
        context: &std::cell::RefCell<&mut boa_engine::Context>,
    ) -> boa_engine::JsResult<boa_engine::Module> {
        log::debug!(
            "Loading imported module: {}, referrer={:?}",
            specifier.to_std_string_escaped(),
            referrer.path()
        );

        // Resolve the specifier first, then check cache with the resolved key.
        let referrer_path = referrer.path();
        let resolved_specifier = match referrer_path {
            Some(path) => {
                let spec_str = specifier.to_std_string_lossy();

                // Try to resolve as absolute URL, otherwise resolve as relative URL with base.
                if let Ok(base_url) = url::Url::parse(&path.to_string_lossy()) {
                    // Always use URL resolution for anything that parses as a URL.
                    match url::Url::options()
                        .base_url(Some(&base_url))
                        .parse(&spec_str)
                    {
                        Ok(new_url) => new_url.to_string(),
                        Err(_) => spec_str.clone(),
                    }
                } else {
                    // Local file path logic.
                    let base = Path::new(&path);
                    let joined = if spec_str.starts_with('/') {
                        PathBuf::from(spec_str.clone())
                    } else {
                        base.parent().unwrap_or(base).join(&spec_str)
                    };
                    joined.to_string_lossy().to_string()
                }
            }
            None => specifier.to_std_string_lossy(),
        };

        log::debug!("Resolved specifier: {}", resolved_specifier);

        // Check cache with resolved specifier to avoid duplicate loading.
        if let Some(module) = self.local_modules.borrow().get(&resolved_specifier) {
            log::debug!("Cache hit for module: {}", resolved_specifier);
            return Ok(module.clone());
        }

        #[cfg(not(feature = "fetch"))]
        {
            let _ = context;
            Err(JsNativeError::typ()
                .with_message(format!("Module '{resolved_specifier}' was not preloaded and the fetch feature is disabled"))
                .into())
        }

        #[cfg(feature = "fetch")]
        {
            let generation = self.generation.get();
            let response = reqwest::get(&resolved_specifier)
                .await
                .and_then(reqwest::Response::error_for_status)
                .map_err(|err| {
                    JsNativeError::typ().with_message(format!("Module {resolved_specifier}: {err}"))
                })?;
            let body = response
                .text()
                .await
                .map_err(|err| JsNativeError::typ().with_message(format!("Module body: {err}")))?;
            // Parallel imports of the same URL must resolve to the *same*
            // Module object. Another request can finish during either await.
            if self.generation.get() != generation {
                return Err(JsNativeError::typ()
                    .with_message("Import superseded by reload")
                    .into());
            }
            if let Some(module) = self.local_modules.borrow().get(&resolved_specifier) {
                return Ok(module.clone());
            }
            let src = boa_engine::Source::from_bytes(body.as_bytes())
                .with_path(Path::new(&resolved_specifier));
            let module = Module::parse(src, None, &mut context.borrow_mut())?;
            self.insert(resolved_specifier, module.clone());
            Ok(module)
        }
    }
}
