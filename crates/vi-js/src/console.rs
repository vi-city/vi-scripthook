use rquickjs::{Ctx, Function, Object, convert::Coerced, function::Rest};
use tracing::{Level, error, field, info, warn};

use crate::exchange;

fn line(parts: Rest<Coerced<String>>) -> String {
  parts.0.into_iter().map(|part| part.0).collect::<Vec<_>>().join(" ")
}

/// One line of `script`'s. Written in a call from another script, it says from which: the code is `script`'s, the
/// call is the other's.
fn write(level: Level, script: &str, text: &str) {
  let callers = exchange::callers();
  // A field whose value is `None` is not written.
  let from = callers.as_ref().map(field::display);
  match level {
    Level::ERROR => error!(target: "script", script = %script, from, "{text}"),
    Level::WARN => warn!(target: "script", script = %script, from, "{text}"),
    _ => info!(target: "script", script = %script, from, "{text}"),
  }
}

/// `console`, writing to the scripthook's log with the name of the `script` that wrote.
pub fn install(ctx: &Ctx<'_>, script: &str) -> rquickjs::Result<()> {
  let console = Object::new(ctx.clone())?;
  for (method, level) in [
    ("log", Level::INFO),
    ("info", Level::INFO),
    ("warn", Level::WARN),
    ("error", Level::ERROR),
  ] {
    let name = script.to_owned();
    console.set(
      method,
      Function::new(ctx.clone(), move |parts| write(level, &name, &line(parts)))?,
    )?;
  }
  ctx.globals().set("console", console)
}
