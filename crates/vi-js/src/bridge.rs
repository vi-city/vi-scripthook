//! `natives`: every wrapped command as a function, `natives.getEntityCoords(ped, true)`, under its name and under
//! each of its aliases.
//!
//! A script passes a command's parameters in order, leaving out those the command only writes through a reference.
//! What a command writes through references comes back with its result: one value as it is, several as an array,
//! the result first, if it has one, then what each reference holds after the call. `null` is zero in the cell, for
//! a parameter the prototypes say may be. A command that takes a raw pointer cannot be called from a script, unless
//! the pointer may be zero. An async command's cancellation token is an `AbortSignal`, or `null` (`token`), and
//! the command is there twice: as a function that gives a promise, and under its name and `_raw` (`tasks`).
//!
//! `unsafe`: a call runs a handler of the game on cells built here.

#![allow(unsafe_code)]

use std::ffi::CString;

use rquickjs::{Array, Ctx, Exception, Function, Object, Value, function::Rest};
use smallvec::SmallVec;
use tracing::error;
use vi_natives::{
  CancellationSource, NativeInfo, Parameter, VmString,
  signature::{Access, Param, Value as Kind},
};

use crate::{
  marshal::{self, Cells},
  meter,
  tasks::Forms,
  token,
};

/// What an async command's other function is named by: the one that takes all the command does, and gives the
/// task.
pub(crate) const RAW: &str = "_raw";

pub fn install<'js>(ctx: &Ctx<'js>) -> rquickjs::Result<()> {
  let natives = Object::new(ctx.clone())?;
  let forms = Forms::new(ctx)?;
  for native in vi_natives::NATIVES {
    let (function, raw) = match native.task {
      Some(of) => {
        let (promised, raw) = forms.of(ctx, native, of)?;
        (promised, Some(raw))
      }
      None => {
        let call = move |ctx: Ctx<'js>, args: Rest<Value<'js>>| call(&ctx, native, args.0);
        (Function::new(ctx.clone(), call)?, None)
      }
    };
    // A command is there under its name and under every other name it is known by: one function.
    for name in std::iter::once(native.name).chain(native.aliases.iter().copied()) {
      let name = camel_case(name);
      add(ctx, &natives, native, name.clone(), &function)?;
      if let Some(raw) = &raw {
        add(ctx, &natives, native, name + RAW, raw)?;
      }
    }
  }
  ctx.globals().set("natives", natives)
}

/// No two commands may share a name, nor take one every object has.
fn add<'js>(
  ctx: &Ctx<'js>,
  natives: &Object<'js>,
  native: &NativeInfo,
  name: String,
  function: &Function<'js>,
) -> rquickjs::Result<()> {
  if natives.contains_key(name.as_str())? {
    error!(command = native.name, "the name {name} is taken already");
    return Err(Exception::throw_type(ctx, &format!("two commands are named {name}")));
  }
  natives.set(name, function.clone())
}

/// `GET_ENTITY_COORDS` as `getEntityCoords`. A command known only by its hash keeps its name as it is,
/// `_0x0207ADBAA8BE3B91`.
pub(crate) fn camel_case(command: &str) -> String {
  let hash = command.strip_prefix("_0x");
  if hash.is_some_and(|digits| digits.bytes().all(|digit| digit.is_ascii_hexdigit())) {
    return command.to_owned();
  }
  let mut words = command.split('_').filter(|word| !word.is_empty());
  let mut name = words.next().unwrap_or_default().to_ascii_lowercase();
  for word in words {
    let (first, rest) = word.split_at(1);
    name.push_str(first);
    name.push_str(&rest.to_ascii_lowercase());
  }
  name
}

/// Where one parameter's cells come from, once every argument is converted.
enum Passed {
  /// Cells of the values, from an index on.
  Cells(usize, usize),
  Text(usize),
  /// The address of a cell of the slots.
  Slot(usize),
  /// The token of one of the sources, as it is when the command is called.
  Token(usize),
  Zero,
}

/// What a command wrote behind a reference: `bytes` of a value of the kind, at a cell of the slots.
struct Written {
  kind: Kind,
  bytes: u16,
  at: usize,
}

/// Everything a call passes, laid out before any address is taken of it. Each list holds in place what a command
/// usually has, so most calls ask the heap for nothing but their strings.
#[derive(Default)]
struct Laid {
  passed: SmallVec<[Passed; 8]>,
  values: Cells,
  texts: SmallVec<[CString; 2]>,
  /// What the signals passed as tokens cancel: kept here through the call.
  sources: SmallVec<[CancellationSource; 1]>,
  /// What the references point at: zero where the script passed nothing.
  slots: Cells,
  slot_alignment: usize,
  written: SmallVec<[Written; 4]>,
}

pub(crate) fn takes(parameter: &Parameter) -> bool {
  !matches!(
    parameter.param,
    Param::Reference {
      access: Access::Out,
      ..
    }
  )
}

/// The cells behind a reference: what the handler reads or writes, and never fewer than a vector's.
fn slot_cells(pointee: Kind, bytes: u16) -> usize {
  pointee.cells().max(usize::from(bytes).div_ceil(8)).max(2)
}

fn aligned_slots(slots: &mut Cells, alignment: usize) -> &mut [u64] {
  if alignment <= align_of::<u64>() {
    return slots;
  }
  let used = slots.len();
  // Reserving the extra cells can move the buffer, so compute the aligned base afterward.
  slots.resize(used + alignment / size_of::<u64>() - 1, 0);
  let start = slots.as_ptr().align_offset(alignment);
  slots.copy_within(..used, start);
  &mut slots[start..start + used]
}

fn lay<'js>(ctx: &Ctx<'js>, native: &NativeInfo, args: Vec<Value<'js>>) -> rquickjs::Result<Laid> {
  let fail = |message: String| Exception::throw_type(ctx, &message);
  let mut args = args.into_iter();
  let mut laid = Laid::default();
  for parameter in native.params {
    let name = parameter.name;
    let arg = if takes(parameter) { args.next() } else { None };
    let given = arg.filter(|arg| !arg.is_null() && !arg.is_undefined());
    let passed = match (parameter.param, given) {
      // What a command writes always has somewhere to go, so the script gets as many values every time: only a
      // reference the command reads and no more is zero for `null`.
      (Param::Reference { pointee, bytes, access }, given)
        if given.is_some() || !parameter.nullable || access != Access::In =>
      {
        let alignment = pointee.reference_alignment();
        let at = laid.slots.len().next_multiple_of(alignment / size_of::<u64>());
        laid.slots.resize(at, 0);
        laid.slot_alignment = laid.slot_alignment.max(alignment);
        if let Some(given) = given.filter(|_| access != Access::Out) {
          marshal::push_cells(ctx, name, pointee, &given, &mut laid.slots)?;
        }
        laid.slots.resize(at + slot_cells(pointee, bytes), 0);
        if access != Access::In {
          laid.written.push(Written {
            kind: pointee,
            bytes,
            at,
          });
        }
        Passed::Slot(at)
      }
      (_, None) if parameter.nullable => Passed::Zero,
      (Param::Value(Kind::CancellationToken), None) => Passed::Zero,
      (Param::Value(Kind::CancellationToken), Some(signal)) => {
        laid.sources.push(token::source(ctx, name, &signal)?);
        Passed::Token(laid.sources.len() - 1)
      }
      // Null is a value of its own for a kind that has one: an entity that is none.
      (Param::Value(kind), given) => {
        let null = Value::new_null(ctx.clone());
        let given = match given {
          None if matches!(kind, Kind::Opaque { cells: 2.., .. }) => &null,
          None => return Err(fail(format!("{}: {name} is missing", native.name))),
          Some(ref given) => given,
        };
        let at = laid.values.len();
        marshal::push_cells(ctx, name, kind, given, &mut laid.values)?;
        Passed::Cells(at, kind.cells())
      }
      (Param::Text, given) => {
        let text = given
          .as_ref()
          .and_then(Value::as_string)
          .and_then(|text| text.to_string().ok());
        let text = text.and_then(|text| CString::new(text).ok());
        laid
          .texts
          .push(text.ok_or_else(|| fail(format!("{name}: expected a string")))?);
        Passed::Text(laid.texts.len() - 1)
      }
      (Param::Pointer | Param::Reference { .. }, _) => {
        return Err(fail(format!(
          "{}: {name} is a raw pointer, which a script cannot pass",
          native.name
        )));
      }
    };
    laid.passed.push(passed);
  }
  Ok(laid)
}

fn call<'js>(ctx: &Ctx<'js>, native: &'static NativeInfo, args: Vec<Value<'js>>) -> rquickjs::Result<Value<'js>> {
  run(ctx, native, args, |ret, written, slots| {
    given(ctx, native, ret, written, slots)
  })
}

/// The cells the command returns for what a script passed: of a command that writes through no reference.
pub(crate) fn returned<'js>(
  ctx: &Ctx<'js>,
  native: &'static NativeInfo,
  args: Vec<Value<'js>>,
) -> rquickjs::Result<Cells> {
  run(ctx, native, args, |ret, _, _| Ok(ret.clone()))
}

/// Calls the command, and has `give` make of it what the caller wants: of the cells it returned, and of what it
/// wrote through references into the slots.
fn run<'js, R>(
  ctx: &Ctx<'js>,
  native: &'static NativeInfo,
  args: Vec<Value<'js>>,
  give: impl FnOnce(&Cells, &[Written], &mut [u64]) -> rquickjs::Result<R>,
) -> rquickjs::Result<R> {
  let expected = native.params.iter().filter(|parameter| takes(parameter)).count();
  if args.len() > expected {
    let message = format!("{} takes {expected} argument(s), not {}", native.name, args.len());
    return Err(Exception::throw_type(ctx, &message));
  }
  let mut laid = lay(ctx, native, args)?;
  let slots = aligned_slots(&mut laid.slots, laid.slot_alignment);

  // Nothing grows from here on, so the addresses taken of the strings and the slots stay good through the call.
  let strings: SmallVec<[VmString<'_>; 2]> = laid.texts.iter().map(|text| VmString::new(text)).collect();
  let slot_base = slots.as_mut_ptr();
  let mut cells = Cells::new();
  for passed in &laid.passed {
    match *passed {
      Passed::Cells(at, count) => cells.extend_from_slice(&laid.values[at..at + count]),
      Passed::Text(index) => cells.push(strings[index].as_cell()),
      Passed::Slot(at) => cells.push(slot_base.wrapping_add(at) as u64),
      Passed::Token(index) => cells.push(laid.sources[index].token().cell()),
      Passed::Zero => cells.push(0),
    }
  }
  let mut ret = Cells::from_elem(0, native.ret.map_or(0, Kind::cells));
  let began = meter::calling();
  // SAFETY: the cells are laid out as the prototype of this command says, with every pointer among them aimed at a
  // string, or at zeroed cells no fewer than the prototype says the handler reads or writes, that outlive the call.
  // Scripts run in the tick, on the game's script thread. Whether the prototype is right is vi-decompiler's word, as
  // for the generated wrappers.
  unsafe { vi_natives::invoke(native.hash, &mut cells, &mut ret) };
  meter::called(native, began);
  give(&ret, &laid.written, slots)
}

/// What a script gets of a call: the command's result, and what it wrote through references.
fn given<'js>(
  ctx: &Ctx<'js>,
  native: &NativeInfo,
  ret: &Cells,
  all_written: &[Written],
  slots: &mut [u64],
) -> rquickjs::Result<Value<'js>> {
  let undefined = Value::new_undefined(ctx.clone());
  let result = native.ret.map(|kind| marshal::from_cells(ctx, kind, ret)).transpose()?;
  if all_written.is_empty() {
    return Ok(result.unwrap_or(undefined));
  }
  for written in all_written {
    // The handler wrote that many bytes: what is above them in the cell is not the value's.
    if written.bytes < 8 {
      slots[written.at] &= (1 << (written.bytes * 8)) - 1;
    }
  }
  let mut written = all_written
    .iter()
    .map(|written| marshal::from_cells(ctx, written.kind, &slots[written.at..]));
  // The one value of a command that gives nothing else is that value, not an array of it.
  if result.is_none() && all_written.len() == 1 {
    return written.next().unwrap_or(Ok(undefined));
  }
  let returned = Array::new(ctx.clone())?;
  for (index, value) in result.map(Ok).into_iter().chain(written).enumerate() {
    returned.set(index, value?)?;
  }
  Ok(returned.into_value())
}
