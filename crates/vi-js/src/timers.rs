use rquickjs::{Ctx, Function};

/// `wait(ms)`: a promise that resolves in the first tick at least `ms` after this one, and never in this one. On the
/// same clock, `setTimeout` and `setInterval`, and `setTick`, which calls a function once a tick. Each returns a
/// number that any of `clearTimeout`, `clearInterval` and `clearTick` stops it by.
///
/// The timers are kept on the scripts' side. A script value that Rust holds on to stays with the thread it was saved
/// on, and the engine does not.
///
/// A callback is not called from `__viAdvance` but queued as a job, as what follows an `await` is: an error it
/// throws is its own and is reported as an unhandled one, and a callback that outruns the tick's time is stopped
/// without the timers behind it being lost.
const SOURCE: &str = r#"
(() => {
  let now = 0;
  let last = 0;
  let timers = [];
  let due = [];
  const ticks = new Map();
  const start = (run, ms, repeats) => {
    const delay = Math.round((ms > 0 ? ms : 0) * 1000);
    const timer = { id: ++last, due: now + delay, delay, run, repeats, stopped: false };
    timers.push(timer);
    return timer.id;
  };
  const callLater = (repeats) => (callback, ms, ...args) => {
    if (typeof callback !== "function") throw new TypeError("expected a function to call");
    const run = (timer) => Promise.resolve().then(() => {
      if (!timer.stopped) callback(...args);
    });
    return start(run, ms, repeats);
  };
  // A timer that is due in this tick is no longer among `timers`, and may still be stopped before its turn.
  const stop = (id) => {
    for (const timer of [...timers, ...due]) if (timer.id === id) timer.stopped = true;
    timers = timers.filter((timer) => !timer.stopped);
    const tick = ticks.get(id);
    if (tick) tick.stopped = true;
    ticks.delete(id);
  };
  globalThis.wait = (ms) => new Promise((resolve) => start(() => resolve(), ms, false));
  globalThis.setTimeout = callLater(false);
  globalThis.setInterval = callLater(true);
  // Once a tick, and not again while what the function returned is pending. An error ends it, as it ends a script.
  globalThis.setTick = (callback) => {
    if (typeof callback !== "function") throw new TypeError("expected a function to call");
    const tick = { stopped: false };
    const id = ++last;
    ticks.set(id, tick);
    (async () => {
      for (;;) {
        await wait(0);
        if (tick.stopped) return;
        await callback();
      }
    })().finally(() => ticks.delete(id));
    return id;
  };
  globalThis.clearTimeout = globalThis.clearInterval = globalThis.clearTick = stop;
  Object.defineProperty(globalThis, "__viAdvance", {
    value: (time, wake) => {
      now = time;
      if (!wake) return;
      due = timers.filter((timer) => timer.due <= time);
      timers = timers.filter((timer) => timer.due > time);
      for (const timer of due) {
        // From this tick and not from when it was due: a tick that comes late is not made up for.
        if (timer.repeats) {
          timer.due = time + timer.delay;
          timers.push(timer);
        }
        timer.run(timer);
      }
    },
  });
})();
"#;

pub fn install(ctx: &Ctx<'_>) -> rquickjs::Result<()> {
  ctx.eval(SOURCE)
}

/// Tells the scripts the time, in whole microseconds since the engine started: whole numbers compare exactly, which
/// fractions of a millisecond do not. With `wake`, starts the timers that are due at it.
pub fn advance(ctx: &Ctx<'_>, micros: u64, wake: bool) -> rquickjs::Result<()> {
  ctx
    .globals()
    .get::<_, Function<'_>>("__viAdvance")?
    .call((micros as f64, wake))
}
