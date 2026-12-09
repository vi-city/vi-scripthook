//! The async commands, each in two forms.
//!
//! `natives.clonePedAsync(ped, …, signal)` gives a promise of the task's result: the script passes what the
//! command takes but its cancellation token and the index of its task's type, then, if it wants, an `AbortSignal`.
//! The type is the one the game's own scripts pass the command (`vi_natives::signature::TaskOf`), named for the
//! script that calls it by the host. The promise is rejected with the signal's reason when the task ends as
//! cancelled, and with an error when it ends as faulted.
//!
//! `natives.clonePedAsync_raw(ped, …, signal, taskTypeIndex)` takes all the command does and gives the task: an
//! object with `status` and `cells(count)`, the first cells of its result. The index is refused unless it names a
//! task's type, of the kind that can hold what the command gives: the game checks nothing, and writes where the
//! type has no room.
//!
//! The promise looks at its task once a tick, from a wait of the timers: the waiting is the script's own, counted
//! and stopped with its other waits.

use std::sync::Arc;

use rquickjs::{Array, BigInt, Ctx, Exception, Function, Value, function::Rest};
use vi_natives::{
  Boxed, HeldTask, NativeInfo,
  signature::{Param, TaskOf, TaskResult, Value as Kind},
};

use crate::{
  bridge,
  marshal::{self, Cells},
};

/// How many cells of a result a script may ask for at once: more than any task has.
const MOST_CELLS: u32 = 16;

const SOURCE: &str = r#"
(() => {
  // Kept from here, so that a script that replaces `wait` changes nothing.
  const later = globalThis.wait;
  const ENDED = 5;
  const CANCELLED = 6;
  class ManagedTask {
    #status;
    #cells;
    constructor(status, cells) {
      this.#status = status;
      this.#cells = cells;
    }
    get status() {
      return this.#status() ?? null;
    }
    cells(count) {
      return this.#cells(count);
    }
  }
  const promised = (start) => async (...args) => {
    const [status, result, signal] = start(...args);
    for (;;) {
      const now = status();
      if (now == null) throw new Error("the task can no longer be read");
      if (now === ENDED) return result();
      if (now === CANCELLED) {
        throw signal?.aborted ? signal.reason : new DOMException("the game cancelled the task", "AbortError");
      }
      if (now > CANCELLED) throw new Error("the game ended the task as faulted");
      await later(0);
    }
  };
  const managed = (start) => (...args) => new ManagedTask(...start(...args));
  return [promised, managed];
})()
"#;

/// Where among what a script passes an async command its token and the index of its task's type are.
#[derive(Clone, Copy)]
struct Shape {
  taken: usize,
  token: usize,
  /// The index is last, and this is its name.
  index: &'static str,
}

impl Shape {
  fn of(native: &NativeInfo) -> Option<Self> {
    let taken: Vec<_> = native
      .params
      .iter()
      .filter(|parameter| bridge::takes(parameter))
      .collect();
    let token = taken
      .iter()
      .position(|parameter| parameter.param == Param::Value(Kind::CancellationToken))?;
    let index = taken.last().filter(|_| token + 1 < taken.len())?;
    Some(Self {
      taken: taken.len(),
      token,
      index: index.name,
    })
  }
}

/// What makes the two forms of the functions that start a command.
pub struct Forms<'js> {
  promised: Function<'js>,
  managed: Function<'js>,
}

impl<'js> Forms<'js> {
  pub fn new(ctx: &Ctx<'js>) -> rquickjs::Result<Self> {
    let made: Array<'js> = ctx.eval(SOURCE)?;
    Ok(Self {
      promised: made.get(0)?,
      managed: made.get(1)?,
    })
  }

  /// The functions of an async command whose task is `of`: the one that gives a promise, and the raw one.
  pub fn of(
    &self,
    ctx: &Ctx<'js>,
    native: &'static NativeInfo,
    of: TaskOf,
  ) -> rquickjs::Result<(Function<'js>, Function<'js>)> {
    let shape = Shape::of(native).ok_or_else(|| {
      let message = format!("{} takes no token and index for its task", native.name);
      Exception::throw_type(ctx, &message)
    })?;
    let start = Function::new(ctx.clone(), move |ctx: Ctx<'js>, args: Rest<Value<'js>>| {
      start(&ctx, native, of, shape, args.0)
    })?;
    let raw = Function::new(ctx.clone(), move |ctx: Ctx<'js>, args: Rest<Value<'js>>| {
      raw(&ctx, native, of, shape, &args.0)
    })?;
    Ok((self.promised.call((start,))?, self.managed.call((raw,))?))
  }
}

fn called<'js>(
  ctx: &Ctx<'js>,
  native: &'static NativeInfo,
  args: &[Value<'js>],
) -> rquickjs::Result<Arc<dyn HeldTask>> {
  let returned = bridge::returned(ctx, native, args)?;
  let task = returned.first().and_then(|cell| vi_natives::adopt(*cell));
  task.ok_or_else(|| Exception::throw_message(ctx, &format!("{}: the command returned no task", native.name)))
}

fn status<'js>(ctx: &Ctx<'js>, task: Arc<dyn HeldTask>) -> rquickjs::Result<Function<'js>> {
  Function::new(ctx.clone(), move || task.status())
}

/// What the promise is made of: how to ask the task's status, how to read its result, and the signal passed.
fn start<'js>(
  ctx: &Ctx<'js>,
  native: &'static NativeInfo,
  of: TaskOf,
  shape: Shape,
  mut args: Vec<Value<'js>>,
) -> rquickjs::Result<Array<'js>> {
  let own = shape.taken - 2;
  if args.len() > own + 1 {
    let message = format!(
      "{} takes {own} argument(s) and a signal, not {}",
      native.name,
      args.len()
    );
    return Err(Exception::throw_type(ctx, &message));
  }
  let index = vi_natives::type_index(of).ok_or_else(|| {
    let message = format!(
      "{}: the game cannot be told the type of this command's task",
      native.name
    );
    Exception::throw_message(ctx, &message)
  })?;
  let undefined = Value::new_undefined(ctx.clone());
  args.resize(own + 1, undefined.clone());
  let signal = args.pop().unwrap_or(undefined.clone());
  let mut own = args.into_iter();
  let all = (0..shape.taken).map(|place| match place {
    place if place == shape.token => signal.clone(),
    place if place + 1 == shape.taken => Value::new_int(ctx.clone(), index),
    _ => own.next().unwrap_or(undefined.clone()),
  });
  let task = called(ctx, native, &all.collect::<Vec<_>>())?;

  let made = Array::new(ctx.clone())?;
  made.set(0, status(ctx, task.clone())?)?;
  let read = move |ctx: Ctx<'js>| result(&ctx, native.name, of, task.as_ref());
  made.set(1, Function::new(ctx.clone(), read)?)?;
  made.set(2, signal)?;
  Ok(made)
}

/// What the task object is made of: how to ask the task's status, and how to read cells of its result.
fn raw<'js>(
  ctx: &Ctx<'js>,
  native: &'static NativeInfo,
  of: TaskOf,
  shape: Shape,
  args: &[Value<'js>],
) -> rquickjs::Result<Array<'js>> {
  let refuse = |why: &str| Exception::throw_type(ctx, &format!("{}: {why}", shape.index));
  let index = args.get(shape.taken - 1).and_then(Value::as_number);
  let index = index
    .filter(|index| index.fract() == 0.0 && (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(index))
    .ok_or_else(|| refuse("expected the index of a task's type"))? as i32;
  let named =
    vi_natives::type_of(index).ok_or_else(|| refuse(&format!("{index} is not the index of a task's type")))?;
  if named.result_is_reference != (of.result() == TaskResult::Boxed) {
    return Err(refuse(&format!(
      "a task of the type {index} cannot hold what {} gives",
      native.name
    )));
  }
  let task = called(ctx, native, args)?;

  let made = Array::new(ctx.clone())?;
  made.set(0, status(ctx, task.clone())?)?;
  let command = native.name;
  let read = move |ctx: Ctx<'js>, count: u32| cells(&ctx, command, task.as_ref(), count);
  made.set(1, Function::new(ctx.clone(), read)?)?;
  Ok(made)
}

fn gone(ctx: &Ctx<'_>, command: &str) -> rquickjs::Error {
  Exception::throw_message(ctx, &format!("{command}: the task can no longer be read"))
}

fn wide<'js>(ctx: &Ctx<'js>, cells: &[u64]) -> rquickjs::Result<Value<'js>> {
  let array = Array::new(ctx.clone())?;
  for (index, cell) in cells.iter().enumerate() {
    array.set(index, BigInt::from_u64(ctx.clone(), *cell)?)?;
  }
  Ok(array.into_value())
}

fn cells<'js>(ctx: &Ctx<'js>, command: &str, task: &dyn HeldTask, count: u32) -> rquickjs::Result<Value<'js>> {
  if count > MOST_CELLS {
    let message = format!("{command}: no task has {count} cells of result");
    return Err(Exception::throw_range(ctx, &message));
  }
  let mut cells = vec![0; count as usize];
  if !task.result(&mut cells) {
    return Err(gone(ctx, command));
  }
  wide(ctx, &cells)
}

/// The result as a script has a value of its kind. What the command did not write of the cells is not the value's.
fn result<'js>(ctx: &Ctx<'js>, command: &str, of: TaskOf, task: &dyn HeldTask) -> rquickjs::Result<Value<'js>> {
  match of.result() {
    TaskResult::Nothing => Ok(Value::new_undefined(ctx.clone())),
    TaskResult::Value { value, bytes } => {
      let mut cells = Cells::from_elem(0, value.cells());
      if !task.result(&mut cells) {
        return Err(gone(ctx, command));
      }
      for (place, cell) in cells.iter_mut().enumerate() {
        let written = usize::from(bytes).saturating_sub(place * 8).min(8);
        if written < 8 {
          *cell &= (1 << (written * 8)) - 1;
        }
      }
      marshal::from_cells(ctx, value, &cells)
    }
    TaskResult::Boxed => match task.boxed().ok_or_else(|| gone(ctx, command))? {
      Boxed::Null => Ok(Value::new_null(ctx.clone())),
      Boxed::Cells(cells) => wide(ctx, &cells),
    },
  }
}
