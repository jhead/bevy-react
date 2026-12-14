(function () {
    const sockets = new Map();

    globalThis.__ws_dispatch_event = function (id, type, data) {
        const ws = sockets.get(id);
        if (!ws) return;

        if (type === 'open') {
            if (ws.readyState !== WebSocket.CONNECTING) return;
            ws.protocol = data.protocol;
            ws._readyState = WebSocket.OPEN;
        } else if (type === 'message') {
            if (ws.readyState !== WebSocket.OPEN) return;
        } else if (type === 'close') {
            ws._readyState = WebSocket.CLOSED;
            sockets.delete(id);
        }

        const event = Object.assign({ type, target: ws }, data);
        const handler = ws['on' + type];
        if (typeof handler === 'function') {
            try { handler.call(ws, event); } catch (e) { console.error('[WebSocket]', e); }
        }
        ws.dispatchEvent(event);
    };

    function WebSocket(url, protocols = []) {
        if (!(this instanceof WebSocket)) {
            throw new TypeError('WebSocket requires new');
        }

        if (typeof protocols === 'string') protocols = [protocols];
        if (!Array.isArray(protocols)) throw new TypeError('Expected WebSocket protocol or list');
        const seen = new Set();
        for (const protocol of protocols) {
            if (typeof protocol !== 'string' || !/^[!#$%&'*+.^_|`~0-9A-Za-z-]+$/.test(protocol) || seen.has(protocol)) {
                throw new SyntaxError('Invalid or duplicate WebSocket protocol');
            }
            seen.add(protocol);
        }

        this._url = String(url);
        this._readyState = WebSocket.CONNECTING;
        this._eventListeners = new Map();
        this.binaryType = 'blob';
        this.bufferedAmount = 0;
        this.extensions = '';
        this.protocol = '';
        this.onopen = this.onmessage = this.onerror = this.onclose = null;
        this._id = __ws_connect(this._url, protocols.join(', '));
        sockets.set(this._id, this);
    }

    WebSocket.CONNECTING = 0;
    WebSocket.OPEN = 1;
    WebSocket.CLOSING = 2;
    WebSocket.CLOSED = 3;
    Object.defineProperties(WebSocket.prototype, {
        url: { get() { return this._url; } },
        readyState: { get() { return this._readyState; } }
    });

    WebSocket.prototype.send = function (data) {
        if (this.readyState === WebSocket.CONNECTING) throw new Error('WebSocket is connecting');
        if (this.readyState !== WebSocket.OPEN) return;
        __ws_send(this._id, data && typeof data === 'object' ? JSON.stringify(data) : String(data));
    };

    WebSocket.prototype.close = function (code = 1000, reason = '') {
        if (this.readyState >= WebSocket.CLOSING) return;
        if (!Number.isInteger(code)) throw new TypeError('Expected an integer close code');
        __ws_close(this._id, code, String(reason));
        this._readyState = WebSocket.CLOSING;
    };

    WebSocket.prototype.addEventListener = function (type, listener) {
        if (!this._eventListeners.has(type)) this._eventListeners.set(type, new Set());
        this._eventListeners.get(type).add(listener);
    };

    WebSocket.prototype.removeEventListener = function (type, listener) {
        const listeners = this._eventListeners.get(type);
        if (listeners) listeners.delete(listener);
    };

    WebSocket.prototype.dispatchEvent = function (event) {
        const listeners = this._eventListeners.get(event.type);
        if (!listeners) return;
        for (const listener of Array.from(listeners)) {
            try { listener.call(this, event); } catch (e) { console.error('[WebSocket]', e); }
        }
    };

    globalThis.WebSocket = WebSocket;
})();
