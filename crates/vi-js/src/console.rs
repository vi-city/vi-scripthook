use rquickjs::{Ctx, Function, Object, convert::Coerced, function::Rest};
use tracing::{error, info, warn};

fn line(parts: Rest<Coerced<String>>) -> String {
  parts.0.into_iter().map(|part| part.0).collect::<Vec<_>>().join(" ")
}

/// `console`, writing to the scripthook's log.
pub fn install(ctx: &Ctx<'_>) -> rquickjs::Result<()> {
  let console = Object::new(ctx.clone())?;
  let log = Function::new(ctx.clone(), |parts| info!(target: "script", "{}", line(parts)))?;
  console.set("log", log.clone())?;
  console.set("info", log)?;
  console.set(
    "warn",
    Function::new(ctx.clone(), |parts| warn!(target: "script", "{}", line(parts)))?,
  )?;
  console.set(
    "error",
    Function::new(ctx.clone(), |parts| error!(target: "script", "{}", line(parts)))?,
  )?;
  ctx.globals().set("console", console)
}
