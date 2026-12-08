use rquickjs::{Ctx, Function};

/// `wait(ms)`: a promise that resolves in the first tick at least `ms` after this one, and never in this one.
///
/// The waits are kept on the scripts' side. A script value that Rust holds on to stays with the thread it was saved
/// on, and the engine does not.
const SOURCE: &str = r#"
(() => {
  let now = 0;
  let waiting = [];
  globalThis.wait = (ms) => new Promise((resolve) => waiting.push({ due: now + Math.round((ms > 0 ? ms : 0) * 1000), resolve }));
  Object.defineProperty(globalThis, "__viAdvance", {
    value: (time, wake) => {
      now = time;
      if (!wake) return;
      const due = waiting.filter((wait) => wait.due <= time);
      waiting = waiting.filter((wait) => wait.due > time);
      for (const wait of due) wait.resolve();
    },
  });
})();
"#;

pub fn install(ctx: &Ctx<'_>) -> rquickjs::Result<()> {
  ctx.eval(SOURCE)
}

/// Tells the scripts the time, in whole microseconds since the engine started: whole numbers compare exactly, which
/// fractions of a millisecond do not. With `wake`, resolves the waits that are due at it.
pub fn advance(ctx: &Ctx<'_>, micros: u64, wake: bool) -> rquickjs::Result<()> {
  ctx
    .globals()
    .get::<_, Function<'_>>("__viAdvance")?
    .call((micros as f64, wake))
}
