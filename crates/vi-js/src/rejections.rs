use rquickjs::{Ctx, Function, Value};
use tracing::error;

/// The promises that were rejected with nothing to take the rejection, kept on the scripts' side as the timers are,
/// until the jobs have run: an `await` or a `catch` of one that was rejected before it was returned takes it only
/// after the engine has told of it.
const SOURCE: &str = r#"
((report) => {
  const unhandled = new Map();
  globalThis.__viRejected = (promise, reason, handled) => {
    if (handled) unhandled.delete(promise);
    else unhandled.set(promise, reason);
  };
  globalThis.__viReportRejected = () => {
    const left = [...unhandled.values()];
    unhandled.clear();
    for (const reason of left) report(reason);
  };
})
"#;

/// Reports what is left unhandled as errors of `script`.
pub fn install(ctx: &Ctx<'_>, script: &str) -> rquickjs::Result<()> {
  let script = script.to_owned();
  let report = Function::new(ctx.clone(), move |reason: Value<'_>| {
    error!(target: "script", script = %script, "{}", crate::describe(&reason.ctx().clone(), reason));
  })?;
  ctx.eval::<Function<'_>, _>(SOURCE)?.call((report,))
}

/// What the engine tells of a promise: rejected with no handler, or given one since.
pub fn told<'js>(ctx: &Ctx<'js>, promise: Value<'js>, reason: Value<'js>, handled: bool) -> rquickjs::Result<()> {
  ctx
    .globals()
    .get::<_, Function<'_>>("__viRejected")?
    .call((promise, reason, handled))
}

/// Reports the rejections nothing has taken, once the jobs that could take them have run.
pub fn report(ctx: &Ctx<'_>) -> rquickjs::Result<()> {
  ctx.globals().get::<_, Function<'_>>("__viReportRejected")?.call(())
}
