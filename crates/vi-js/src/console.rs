use rquickjs::{Ctx, Function, Object, convert::Coerced, function::Rest};
use tracing::{error, info, warn};

fn line(parts: Rest<Coerced<String>>) -> String {
  parts.0.into_iter().map(|part| part.0).collect::<Vec<_>>().join(" ")
}

/// `console`, writing to the scripthook's log with the name of the `script` that wrote.
pub fn install(ctx: &Ctx<'_>, script: &str) -> rquickjs::Result<()> {
  let console = Object::new(ctx.clone())?;
  let name = script.to_owned();
  let log = Function::new(
    ctx.clone(),
    move |parts| info!(target: "script", script = %name, "{}", line(parts)),
  )?;
  console.set("log", log.clone())?;
  console.set("info", log)?;
  let name = script.to_owned();
  console.set(
    "warn",
    Function::new(
      ctx.clone(),
      move |parts| warn!(target: "script", script = %name, "{}", line(parts)),
    )?,
  )?;
  let name = script.to_owned();
  console.set(
    "error",
    Function::new(
      ctx.clone(),
      move |parts| error!(target: "script", script = %name, "{}", line(parts)),
    )?,
  )?;
  ctx.globals().set("console", console)
}
