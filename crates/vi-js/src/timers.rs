use std::{
  rc::Rc,
  time::{Duration, Instant},
};

use rquickjs::{Ctx, Function, Persistent, Promise, function::Opt};
use tracing::error;

use crate::Shared;

/// `wait(ms)`: a promise that resolves in the first tick at least `ms` after this one, and never in this one.
pub fn install<'js>(ctx: &Ctx<'js>, shared: Rc<Shared>) -> rquickjs::Result<()> {
  let wait = Function::new(
    ctx.clone(),
    move |ctx: Ctx<'js>, ms: Opt<f64>| -> rquickjs::Result<Promise<'js>> {
      let (promise, resolve, _reject) = ctx.promise()?;
      let ms = ms.0.filter(|ms| ms.is_finite() && *ms > 0.0).unwrap_or(0.0);
      let due = shared.now.get() + Duration::from_secs_f64(ms / 1000.0);
      shared.timers.borrow_mut().push((due, Persistent::save(&ctx, resolve)));
      Ok(promise)
    },
  )?;
  ctx.globals().set("wait", wait)
}

/// Resolves the waits that are due at `now`.
pub fn fire(ctx: &Ctx<'_>, shared: &Shared, now: Instant) {
  // Taken out before any is resolved: resolving runs no script yet, but nothing here should rely on that.
  let due: Vec<_> = {
    let mut timers = shared.timers.borrow_mut();
    let (due, waiting) = timers.drain(..).partition(|(at, _)| *at <= now);
    *timers = waiting;
    due
  };
  for (_, resolve) in due {
    if let Err(error) = resolve.restore(ctx).and_then(|resolve| resolve.call::<_, ()>(())) {
      error!(target: "script", %error, "a wait could not be resolved");
    }
  }
}
