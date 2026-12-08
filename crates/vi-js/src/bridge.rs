//! `natives`: every wrapped command as a function, `natives.getEntityCoords(ped, true)`.
//!
//! A script passes a command's parameters in order, leaving out those the command only writes through a pointer. A
//! command with pointer parameters returns an array: its result, if it has one, then what each pointer holds after
//! the call. A command that takes a raw pointer cannot be called from a script.
//!
//! `unsafe`: a call runs a handler of the game on cells built here.

#![allow(unsafe_code)]

use std::ffi::CString;

use rquickjs::{Array, Ctx, Exception, Function, Object, Value, function::Rest};
use tracing::error;
use vi_natives::{
  NativeInfo, VmString,
  signature::{Access, Param},
};

use crate::{
  marshal::{self, Cells},
  meter,
};

pub fn install<'js>(ctx: &Ctx<'js>) -> rquickjs::Result<()> {
  let natives = Object::new(ctx.clone())?;
  for native in vi_natives::NATIVES {
    let name = camel_case(native.name);
    // A command is named without its namespace, so no two may share a name, nor take one every object has.
    if natives.contains_key(name.as_str())? {
      error!(
        command = native.name,
        namespace = native.namespace,
        "the name {name} is taken already"
      );
      return Err(Exception::throw_type(ctx, &format!("two commands are named {name}")));
    }
    let function = Function::new(ctx.clone(), move |ctx: Ctx<'js>, args: Rest<Value<'js>>| {
      call(&ctx, native, args.0)
    })?;
    natives.set(name, function)?;
  }
  ctx.globals().set("natives", natives)
}

/// `GET_ENTITY_COORDS` as `getEntityCoords`. A command known only by its hash keeps the catalog's name for it,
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

/// Where one parameter's cell comes from, once every argument is converted.
enum Passed {
  Cells(Cells, usize),
  Text(usize),
  Slot(usize),
}

fn call<'js>(ctx: &Ctx<'js>, native: &'static NativeInfo, args: Vec<Value<'js>>) -> rquickjs::Result<Value<'js>> {
  let takes = |param: &Param| {
    !matches!(
      param,
      Param::Reference {
        access: Access::Out,
        ..
      }
    )
  };
  let expected = native.params.iter().filter(|(_, param)| takes(param)).count();
  if args.len() > expected {
    let message = format!("{} takes {expected} argument(s), not {}", native.name, args.len());
    return Err(Exception::throw_type(ctx, &message));
  }

  let undefined = Value::new_undefined(ctx.clone());
  let mut args = args.into_iter();
  let mut passed = Vec::with_capacity(native.params.len());
  let mut texts = Vec::new();
  let mut slots: Vec<Cells> = Vec::new();
  let mut references = Vec::new();
  for (name, param) in native.params {
    let arg = if takes(param) { args.next() } else { None };
    passed.push(match *param {
      Param::Value(kind) => {
        let arg = arg.ok_or_else(|| Exception::throw_type(ctx, &format!("{}: {name} is missing", native.name)))?;
        Passed::Cells(marshal::to_cells(ctx, name, kind, &arg)?, kind.cells())
      }
      Param::Text => {
        let text = arg
          .as_ref()
          .and_then(Value::as_string)
          .and_then(|text| text.to_string().ok());
        let text = text.and_then(|text| CString::new(text).ok());
        texts.push(text.ok_or_else(|| Exception::throw_type(ctx, &format!("{name}: expected a string")))?);
        Passed::Text(texts.len() - 1)
      }
      Param::Pointer => {
        let message = format!("{}: {name} is a raw pointer, which a script cannot pass", native.name);
        return Err(Exception::throw_type(ctx, &message));
      }
      Param::Reference { pointee, .. } => {
        slots.push(marshal::to_slot(
          ctx,
          name,
          pointee,
          arg.as_ref().unwrap_or(&undefined),
        )?);
        references.push(pointee);
        Passed::Slot(slots.len() - 1)
      }
    });
  }

  // Neither list grows from here on, so the addresses taken of their elements stay good through the call.
  let strings: Vec<VmString<'_>> = texts.iter().map(|text| VmString::new(text)).collect();
  let slot_base = slots.as_mut_ptr();
  let mut cells = Vec::new();
  for passed in &passed {
    match *passed {
      Passed::Cells(value, count) => cells.extend_from_slice(&value[..count]),
      Passed::Text(index) => cells.push(strings[index].as_cell()),
      Passed::Slot(index) => cells.push(slot_base.wrapping_add(index) as u64),
    }
  }
  let mut ret: Cells = [0, 0];
  let ret_cells = native.ret.map_or(0, |kind| kind.cells());
  let began = meter::calling();
  // SAFETY: the cells are laid out as the catalog's signature of this command says, with every pointer among them
  // aimed at 16 bytes or a string that outlive the call. Scripts run in the tick, on the game's script thread. Whether
  // the signature is right is the catalog's word, as for the generated wrappers.
  unsafe { vi_natives::invoke(native.hash, &mut cells, &mut ret[..ret_cells]) };
  meter::called(native, began);

  let result = native.ret.map(|kind| marshal::from_cells(ctx, kind, ret)).transpose()?;
  if references.is_empty() {
    return Ok(result.unwrap_or(undefined));
  }
  let returned = Array::new(ctx.clone())?;
  let written = references
    .iter()
    .zip(&slots)
    .map(|(pointee, slot)| marshal::from_slot(ctx, *pointee, *slot));
  for (index, value) in result.map(Ok).into_iter().chain(written).enumerate() {
    returned.set(index, value?)?;
  }
  Ok(returned.into_value())
}
