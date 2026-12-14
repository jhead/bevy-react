use boa_engine::{Context, Source};

/// Register environment shims for browser/Node.js compatibility.
///
/// Timers (`setTimeout` / `setInterval`) come from `boa_runtime::TimeoutExtension`
/// and are drained by the job executor — do not reimplement them here.
pub(crate) fn register_environment_shims(context: &mut Context) -> boa_engine::JsResult<()> {
    let shims = r#"
(function() {
    // 1. Global Object & Window
    globalThis.window = globalThis;
    globalThis.self = globalThis;

    // 2. Location (needed for URL resolution with relative paths)
    globalThis.location = {
        href: 'http://localhost:5173/',
        origin: 'http://localhost:5173',
        protocol: 'http:',
        host: 'localhost:5173',
        hostname: 'localhost',
        port: '5173',
        pathname: '/',
        search: '',
        hash: ''
    };

    // 3. Process Environment (needed for React production/development mode checks)
    globalThis.process = {
        env: {
            NODE_ENV: '__NODE_ENV__'
        }
    };

    // Remember the actual module instance that rendered each root. Importing
    // by name on teardown can return a different instance after reloads.
    const applications = new Map();
    const pending = new Map();
    globalThis.__react_unmount_root = function(rootId) {
        pending.delete(rootId);
        const app = applications.get(rootId);
        applications.delete(rootId);
        if (app && typeof app.unmount === 'function') app.unmount(rootId);
    };
    globalThis.__react_mount_root = async function(rootId, modulePromise, ticket) {
        pending.set(rootId, ticket);
        try {
            const mod = await modulePromise;
            // The root was removed or its source changed during the import.
            if (pending.get(rootId) !== ticket) return;
            if (!mod.default || typeof mod.default.render !== 'function') {
                throw new Error('Expected a default export from createBevyApp');
            }
            globalThis.__react_unmount_root(rootId);
            applications.set(rootId, mod.default);
            let failed = false;
            mod.default.render(rootId, (message) => {
                failed = true;
                __react_mount_result(rootId, ticket, String(message));
            });
            if (!failed) __react_mount_result(rootId, ticket);
        } catch (err) {
            if (pending.get(rootId) === ticket) pending.delete(rootId);
            __react_mount_result(rootId, ticket, String(err));
            console.error('Failed to mount React root ' + rootId + ': ' + String(err), err?.stack);
        }
    };

    // 4. RequestAnimationFrame (simulated with setTimeout from boa_runtime)
    globalThis.requestAnimationFrame = function(callback) {
        return setTimeout(function() { callback(Date.now()); }, 16);
    };
    
    globalThis.cancelAnimationFrame = function(id) {
        clearTimeout(id);
    };

    // 5. MessageChannel (React Scheduler)
    // Uses setTimeout(0) to schedule a macrotask, yielding to the event loop.
    globalThis.MessageChannel = function MessageChannel() {
        var self = this;
        this.port1 = {
            onmessage: null,
            postMessage: function(data) {
                if (self.port2.onmessage) {
                    setTimeout(function() {
                        self.port2.onmessage({ data: data });
                    }, 0);
                }
            }
        };
        this.port2 = {
            onmessage: null,
            postMessage: function(data) {
                if (self.port1.onmessage) {
                    setTimeout(function() {
                        self.port1.onmessage({ data: data });
                    }, 0);
                }
            }
        };
    };

    // 6. Performance
    if (!globalThis.performance) {
        globalThis.performance = {
            now: function() { return Date.now(); }
        };
    }

    // 7. Date locale shims — Boa has no Intl; Date#toLocaleString throws
    // "Function Unimplemented" and will blank a React tree that uses it.
    (function() {
        function formatDateFallback(date, _locales, options) {
            try {
                if (options && options.hour !== undefined) {
                    var h = date.getHours();
                    var m = date.getMinutes();
                    var s = date.getSeconds();
                    var pad = function(n) { return n < 10 ? '0' + n : '' + n; };
                    return pad(h) + ':' + pad(m) + ':' + pad(s);
                }
            } catch (e) {}
            return date.toISOString();
        }
        var proto = Date.prototype;
        var methods = ['toLocaleString', 'toLocaleDateString', 'toLocaleTimeString'];
        for (var i = 0; i < methods.length; i++) {
            (function(name) {
                var original = proto[name];
                proto[name] = function(locales, options) {
                    try {
                        if (typeof original === 'function') {
                            return original.call(this, locales, options);
                        }
                    } catch (e) {}
                    return formatDateFallback(this, locales, options);
                };
            })(methods[i]);
        }
        if (typeof globalThis.Intl === 'undefined') {
            globalThis.Intl = {
                DateTimeFormat: function(_locales, options) {
                    this.format = function(value) {
                        var d = value instanceof Date ? value : new Date(value);
                        return formatDateFallback(d, _locales, options);
                    };
                },
                NumberFormat: function() {
                    this.format = function(value) { return String(value); };
                }
            };
        }
    })();

    console.log('[Shims] Environment initialized (window, process, rAF, MessageChannel, Date locale)');
})();
    "#;

    let env = if cfg!(debug_assertions) {
        "development"
    } else {
        "production"
    };
    let shims = shims.replace("__NODE_ENV__", env);
    context.eval(Source::from_bytes(shims.as_bytes()))?;
    Ok(())
}
