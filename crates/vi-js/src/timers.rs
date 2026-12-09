use rquickjs::{Array, Ctx, Function};

use crate::meter::Timers;

/// `wait(ms)`: a promise that resolves in the first tick at least `ms` after this one, and never in this one. On the
/// same clock, `setTimeout` and `setInterval`, and `setTick`, which calls a function once a tick. Each returns a
/// number that any of `clearTimeout`, `clearInterval` and `clearTick` stops it by.
///
/// The timers are kept on the scripts' side. A script value that Rust holds on to stays with the thread it was saved
/// on, and the engine does not.
///
/// A callback is not called when its timer is due but queued as a job, as what follows an `await` is: an error it
/// throws is its own and is reported as an unhandled one, and a callback that outruns the tick's time is stopped
/// without the timers behind it being lost.
///
/// A timer has an owner, the code that was running when it was asked for: in the engine of code run on request the
/// runs are many, and each is woken, measured and stopped apart. A script is the one owner of its engine, zero.
const SOURCE: &str = r#"
(() => {
  let now = 0;
  let last = 0;
  let timers = [];
  let due = [];
  let owner = 0;
  const ticks = new Map();
  const start = (run, ms, repeats, kind) => {
    const delay = Math.round((ms > 0 ? ms : 0) * 1000);
    const timer = { id: ++last, due: now + delay, delay, run, repeats, kind, owner, stopped: false };
    timers.push(timer);
    return timer.id;
  };
  const callLater = (repeats) => (callback, ms, ...args) => {
    if (typeof callback !== "function") throw new TypeError("expected a function to call");
    const run = (timer) => Promise.resolve().then(() => {
      if (!timer.stopped) callback(...args);
    });
    return start(run, ms, repeats, repeats ? "interval" : "timeout");
  };
  // A timer that is due in this tick is no longer among `timers`, and may still be stopped before its turn.
  const stop = (id) => {
    for (const timer of [...timers, ...due]) if (timer.id === id) timer.stopped = true;
    timers = timers.filter((timer) => !timer.stopped);
    const tick = ticks.get(id);
    if (tick) tick.stopped = true;
    ticks.delete(id);
  };
  const sleep = (ms, kind) => new Promise((resolve) => start(() => resolve(), ms, false, kind));
  globalThis.wait = (ms) => sleep(ms, "wait");
  globalThis.setTimeout = callLater(false);
  globalThis.setInterval = callLater(true);
  // Once a tick, and not again while what the function returned is pending. An error ends it, as it ends a script.
  globalThis.setTick = (callback) => {
    if (typeof callback !== "function") throw new TypeError("expected a function to call");
    const tick = { stopped: false, owner };
    const id = ++last;
    ticks.set(id, tick);
    (async () => {
      for (;;) {
        await sleep(0, "tick");
        if (tick.stopped) return;
        await callback();
      }
    })().finally(() => ticks.delete(id));
    return id;
  };
  globalThis.clearTimeout = globalThis.clearInterval = globalThis.clearTick = stop;
  // What is due joins what was due and has not had its turn, which a turn that failed leaves. What has had its
  // turn stays among `due` until the next tick, to be stopped by a timer whose turn comes after it.
  const collect = () => {
    const waiting = due.filter((timer) => !timer.fired);
    const ready = timers.filter((timer) => timer.due <= now);
    timers = timers.filter((timer) => timer.due > now);
    for (const timer of ready) {
      timer.fired = false;
      // From this tick and not from when it was due: a tick that comes late is not made up for.
      if (timer.repeats) {
        timer.due = now + timer.delay;
        timers.push(timer);
      }
    }
    // An interval may be both: left waiting, and due again.
    due = [...new Set([...waiting, ...ready])];
  };
  const fire = (mine) => {
    for (const timer of due.filter((timer) => !timer.fired && mine(timer))) {
      timer.fired = true;
      if (!timer.stopped) timer.run(timer);
    }
  };
  const define = (name, value) => Object.defineProperty(globalThis, name, { value });
  define("__viAdvance", (time, wake) => {
    now = time;
    if (!wake) return;
    collect();
    fire(() => true);
  });
  // The owners with a timer due now, each to be given its turn by `__viFire`.
  define("__viDue", () => {
    collect();
    return [...new Set(due.filter((timer) => !timer.fired).map((timer) => timer.owner))];
  });
  define("__viFire", (of) => {
    owner = of;
    fire((timer) => timer.owner === of);
  });
  // Whose the timers asked for from here on are.
  define("__viAs", (of) => {
    owner = of;
  });
  define("__viOwner", () => owner);
  // Of every owner, or of one.
  define("__viTimers", (of) => {
    const mine = (thing) => of === undefined || thing.owner === of;
    const count = (kind) => timers.filter((timer) => timer.kind === kind && mine(timer)).length;
    return [count("wait"), count("timeout"), count("interval"), [...ticks.values()].filter(mine).length];
  });
  define("__viStop", (of) => {
    for (const timer of [...timers, ...due]) if (timer.owner === of) timer.stopped = true;
    timers = timers.filter((timer) => !timer.stopped);
    for (const [id, tick] of ticks) {
      if (tick.owner !== of) continue;
      tick.stopped = true;
      ticks.delete(id);
    }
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

/// The owners with a timer due at the time last told, each to be given its turn with `fire`.
pub fn due(ctx: &Ctx<'_>) -> rquickjs::Result<Vec<u32>> {
  ctx.globals().get::<_, Function<'_>>("__viDue")?.call(())
}

/// Starts the timers of `owner` that are due. What they queued is the owner's, and runs when the jobs are run.
pub fn fire(ctx: &Ctx<'_>, owner: u32) -> rquickjs::Result<()> {
  ctx.globals().get::<_, Function<'_>>("__viFire")?.call((owner,))
}

/// What the script is waiting for. A timer that is due in the tick being run is not among them.
pub fn count(ctx: &Ctx<'_>) -> rquickjs::Result<Timers> {
  let count: Function<'_> = ctx.globals().get("__viTimers")?;
  counted(&count.call(())?)
}

/// The numbers of `__viTimers`, in its order.
pub fn counted(numbers: &Array<'_>) -> rquickjs::Result<Timers> {
  Ok(Timers {
    waits: numbers.get(0)?,
    timeouts: numbers.get(1)?,
    intervals: numbers.get(2)?,
    ticks: numbers.get(3)?,
  })
}
