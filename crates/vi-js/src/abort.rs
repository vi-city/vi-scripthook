use rquickjs::Ctx;

/// `AbortController` and `AbortSignal` as the web has them, written in JavaScript.
///
/// The engine has no `EventTarget`: a signal has the one event `abort`, which comes once, so the options of a
/// listener (`once`) change nothing and are not read.
///
/// Known limit: a signal made by `AbortSignal.any` is held by each signal it follows until that one aborts, where the
/// web lets go of one nobody listens to.
const SOURCE: &str = r#"
(() => {
  // Installed after the timers. Kept from here, so that a script that replaces `setTimeout` changes nothing.
  const later = globalThis.setTimeout;
  const states = new WeakMap();
  const held = new WeakMap();
  const of = (signal) => {
    const state = states.get(signal);
    if (!state) throw new TypeError("expected an AbortSignal");
    return state;
  };
  const create = () => {
    const signal = Object.create(AbortSignal.prototype);
    states.set(signal, { aborted: false, reason: undefined, listeners: [], followers: [], handler: null, relay: null });
    return signal;
  };
  // Every signal that follows is aborted before any of them is told, as on the web.
  const mark = (signal, reason, marked) => {
    const state = of(signal);
    if (state.aborted) return marked;
    state.aborted = true;
    state.reason = reason;
    marked.push(signal);
    for (const follower of state.followers) mark(follower, reason, marked);
    state.followers = [];
    return marked;
  };
  const tell = (signal) => {
    const state = of(signal);
    const event = { type: "abort", target: signal, currentTarget: signal };
    for (const listener of [...state.listeners]) {
      // One that a listener before it removed.
      if (!state.listeners.includes(listener)) continue;
      try {
        listener.call(signal, event);
      } catch (error) {
        // Reported as an unhandled error, like a timer's: the listeners after it are still told.
        Promise.reject(error);
      }
    }
    state.listeners = [];
  };
  const abort = (signal, reason) => {
    const given = reason === undefined ? new DOMException("signal is aborted without reason", "AbortError") : reason;
    for (const marked of mark(signal, given, [])) tell(marked);
  };
  class AbortSignal {
    constructor() {
      throw new TypeError("an AbortSignal is made by an AbortController");
    }
    get aborted() {
      return of(this).aborted;
    }
    get reason() {
      return of(this).reason;
    }
    get onabort() {
      return of(this).handler;
    }
    // Told in the place among the listeners it had when it was first set, as on the web.
    set onabort(handler) {
      const state = of(this);
      state.handler = typeof handler === "function" ? handler : null;
      if (!state.handler || state.relay || state.aborted) return;
      state.relay = (event) => state.handler?.call(this, event);
      state.listeners.push(state.relay);
    }
    throwIfAborted() {
      const state = of(this);
      if (state.aborted) throw state.reason;
    }
    addEventListener(type, listener) {
      const state = of(this);
      if (typeof listener !== "function") throw new TypeError("expected a function to call");
      if (type !== "abort" || state.aborted || state.listeners.includes(listener)) return;
      state.listeners.push(listener);
    }
    removeEventListener(type, listener) {
      const state = of(this);
      if (type === "abort") state.listeners = state.listeners.filter((known) => known !== listener);
    }
    static abort(reason) {
      const signal = create();
      abort(signal, reason);
      return signal;
    }
    static timeout(ms) {
      const signal = create();
      later(() => abort(signal, new DOMException("signal timed out", "TimeoutError")), ms);
      return signal;
    }
    static any(signals) {
      const followed = [...signals].map(of);
      const signal = create();
      const over = followed.find((state) => state.aborted);
      if (over) abort(signal, over.reason);
      else for (const state of followed) state.followers.push(signal);
      return signal;
    }
  }
  class AbortController {
    constructor() {
      held.set(this, create());
    }
    get signal() {
      const signal = held.get(this);
      if (!signal) throw new TypeError("expected an AbortController");
      return signal;
    }
    abort(reason) {
      abort(this.signal, reason);
    }
  }
  globalThis.AbortSignal = AbortSignal;
  globalThis.AbortController = AbortController;
})();
"#;

pub fn install(ctx: &Ctx<'_>) -> rquickjs::Result<()> {
  ctx.eval(SOURCE)
}
