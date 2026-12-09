//! An `AbortSignal` as the cancellation token of an async command: a source is made in the game for the call, and
//! cancelled when the signal aborts.
//!
//! The signal does not keep the source, which goes with the command's task: aborting after that does nothing.
//!
//! Known limit: a signal keeps a listener for every call it was passed to until it aborts.

use rquickjs::{Ctx, Exception, Function, Object, Value, function::This};
use vi_natives::CancellationSource;

/// The source the signal cancels. A signal that has aborted already throws its reason, as `fetch` does with one:
/// the command is not called.
pub fn source<'js>(ctx: &Ctx<'js>, name: &str, signal: &Value<'js>) -> rquickjs::Result<CancellationSource> {
  let class: Object = ctx.globals().get("AbortSignal")?;
  let signal = signal
    .as_object()
    .filter(|signal| signal.is_instance_of(&class))
    .ok_or_else(|| Exception::throw_type(ctx, &format!("{name}: expected an AbortSignal or null")))?;
  if signal.get::<_, bool>("aborted")? {
    return Err(ctx.throw(signal.get("reason")?));
  }
  let source = CancellationSource::new()
    .ok_or_else(|| Exception::throw_message(ctx, &format!("{name}: the game gave no source of cancellation")))?;
  let cancelled = source.downgrade();
  let cancel = Function::new(ctx.clone(), move || cancelled.cancel())?;
  let listen: Function = signal.get("addEventListener")?;
  listen.call::<_, ()>((This(signal.clone()), "abort", cancel))?;
  Ok(source)
}
