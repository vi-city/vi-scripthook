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

mod faction_trace;
mod managed_output;

use std::ffi::CString;

use managed_output::{ManagedSnapshot, ManagedStorage};
use rquickjs::{Array, Ctx, Exception, Function, Object, TypedArray, Value, function::Rest, qjs};
use smallvec::SmallVec;
use tracing::error;
use vi_natives::{
  CancellationSource, EntityReference, NativeInfo, PackedHash32Array, Parameter, ShapeTestEntityList, VmString,
  signature::{Access, ManagedOutput, Param, Value as Kind},
  types::Entity,
};

use crate::{
  marshal::{self, Cells, ParsedInputRecord},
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
        let call = move |ctx: Ctx<'js>, args: Rest<Value<'js>>| call(&ctx, native, &args.0);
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
  InputRecord(usize),
  EntityList(usize),
  EntityReference(usize),
  PackedHash32Array(usize),
  /// The address of a cell of the slots.
  Slot(usize),
  /// The token of one of the sources, as it is when the command is called.
  Token(usize),
  IndirectSlot {
    pointer: usize,
    target: usize,
  },
  ByteBuffer(usize),
  Managed(ManagedOutput),
  Zero,
}

/// What a command wrote behind a reference: `bytes` of a value of the kind, at a cell of the slots.
enum Written {
  Slot { kind: Kind, bytes: u16, at: usize },
  ByteBuffer(usize),
  Managed,
}

/// Everything a call passes, laid out before any address is taken of it. Each list holds in place what a command
/// usually has, so most calls ask the heap for nothing but their strings.
#[derive(Default)]
struct Laid<'js> {
  passed: SmallVec<[Passed; 8]>,
  values: Cells,
  texts: SmallVec<[CString; 2]>,
  /// What the signals passed as tokens cancel: kept here through the call.
  sources: SmallVec<[CancellationSource; 1]>,
  input_records: SmallVec<[ParsedInputRecord; 1]>,
  entity_lists: SmallVec<[ShapeTestEntityList; 1]>,
  entity_handles: SmallVec<[Entity; 1]>,
  hash_arrays: SmallVec<[PackedHash32Array; 1]>,
  /// What the references point at: zero where the script passed nothing.
  slots: Cells,
  slot_alignment: usize,
  byte_buffers: SmallVec<[TypedArray<'js, u8>; 1]>,
  written: SmallVec<[Written; 4]>,
}

pub(crate) fn requires_reference_input(kind: Kind) -> bool {
  matches!(
    kind,
    Kind::Dwords { .. }
      | Kind::CameraStateRecord
      | Kind::SkyCameraSwitchParameters
      | Kind::EventStartData
      | Kind::ItemInteractionStartParameters
      | Kind::ScriptContextSlotFlags
      | Kind::TaggedParameterRecord
  )
}

pub(crate) fn takes(parameter: &Parameter) -> bool {
  !matches!(
    parameter.param,
    Param::ByteBufferOut { .. }
      | Param::CombatContextOut
      | Param::Reference {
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

fn byte_buffer<'js>(
  ctx: &Ctx<'js>,
  parameters: &[Parameter],
  length_parameter: usize,
  args: &[Value<'js>],
) -> rquickjs::Result<TypedArray<'js, u8>> {
  let script_index = parameters[..length_parameter]
    .iter()
    .filter(|parameter| takes(parameter))
    .count();
  let length_kind = parameters[length_parameter].param;
  let limit = if matches!(length_kind, Param::Value(Kind::Int { signed: true, .. })) {
    f64::from(i32::MAX)
  } else {
    f64::from(u32::MAX)
  };
  let length = args
    .get(script_index)
    .and_then(Value::as_number)
    .filter(|length| length.fract() == 0.0 && (1.0..=limit).contains(length))
    .ok_or_else(|| {
      Exception::throw_range(
        ctx,
        &format!(
          "{}: expected a positive byte length within the native parameter's range",
          parameters[length_parameter].name
        ),
      )
    })?;
  let length = Value::new_number(ctx.clone(), length);
  let mut argv = [length.as_raw()];
  // SAFETY: argv holds a live number in this context. The intrinsic allocates a fresh zeroed array, under the
  // QuickJS memory limit and without running a script-supplied constructor.
  let array = unsafe {
    let raw = qjs::JS_NewTypedArray(
      ctx.as_raw().as_ptr(),
      1,
      argv.as_mut_ptr(),
      qjs::JSTypedArrayEnum_JS_TYPED_ARRAY_UINT8,
    );
    if qjs::JS_IsException(raw) {
      return Err(rquickjs::Error::Exception);
    }
    Value::from_raw(ctx.clone(), raw)
  };
  TypedArray::from_value(array)
}

fn lay_value<'js>(
  ctx: &Ctx<'js>,
  native: &NativeInfo,
  name: &str,
  kind: Kind,
  given: Option<&Value<'js>>,
  cells: &mut Cells,
) -> rquickjs::Result<Passed> {
  // The all-zero multi-cell handle is how the VM represents a missing object.
  let null = Value::new_null(ctx.clone());
  let given = match given {
    None if matches!(kind, Kind::Opaque { cells: 2.., .. }) => &null,
    None => {
      return Err(Exception::throw_type(
        ctx,
        &format!("{}: {name} is missing", native.name),
      ));
    }
    Some(given) => given,
  };
  let at = cells.len();
  marshal::push_cells(ctx, name, kind, given, cells)?;
  Ok(Passed::Cells(at, kind.cells()))
}

fn lay_two_slot_index(
  ctx: &Ctx<'_>,
  name: &str,
  given: Option<&Value<'_>>,
  cells: &mut Cells,
) -> rquickjs::Result<Passed> {
  let slot = match given.and_then(marshal::number) {
    Some(0.0) => 0,
    Some(1.0) => 1,
    _ => {
      return Err(Exception::throw_type(ctx, &format!("{name}: expected slot 0 or 1")));
    }
  };
  let at = cells.len();
  cells.push(slot);
  Ok(Passed::Cells(at, 1))
}

fn lay_entity_reference(
  name: &str,
  given: Option<&Value<'_>>,
  entities: &mut SmallVec<[Entity; 1]>,
) -> rquickjs::Result<Passed> {
  let mut cells = Cells::new();
  let entity = if let Some(given) = given {
    marshal::push_cells(
      given.ctx(),
      name,
      Kind::Opaque {
        name: "entity",
        cells: 2,
      },
      given,
      &mut cells,
    )?;
    Entity([cells[0], cells[1]])
  } else {
    Entity([0; 2])
  };
  let at = entities.len();
  entities.push(entity);
  Ok(Passed::EntityReference(at))
}

fn lay_hash32_array<'js>(
  ctx: &Ctx<'js>,
  name: &str,
  given: Option<&Value<'js>>,
  arrays: &mut SmallVec<[PackedHash32Array; 1]>,
) -> rquickjs::Result<Passed> {
  let given = given.ok_or_else(|| Exception::throw_type(ctx, &format!("{name}: expected an array of hashes")))?;
  let at = arrays.len();
  arrays.push(marshal::packed_hash32_array(ctx, name, given)?);
  Ok(Passed::PackedHash32Array(at))
}

fn lay_reference<'js>(
  ctx: &Ctx<'js>,
  native: &NativeInfo,
  name: &str,
  (pointee, bytes, access): (Kind, u16, Access),
  given: Option<&Value<'js>>,
  laid: &mut Laid<'js>,
) -> rquickjs::Result<Passed> {
  if requires_reference_input(pointee) && access != Access::Out && given.is_none() {
    return Err(Exception::throw_type(
      ctx,
      &format!("{}: {name} is missing", native.name),
    ));
  }
  let alignment = pointee.reference_alignment();
  let offset = pointee.reference_alignment_offset() / size_of::<u64>();
  let at = (laid.slots.len() + offset).next_multiple_of(alignment / size_of::<u64>()) - offset;
  laid.slots.resize(at, 0);
  laid.slot_alignment = laid.slot_alignment.max(alignment);
  if let Some(given) = given.filter(|_| access != Access::Out) {
    marshal::push_cells(ctx, name, pointee, given, &mut laid.slots)?;
  }
  laid.slots.resize(at + slot_cells(pointee, bytes), 0);
  if access != Access::In {
    laid.written.push(Written::Slot {
      kind: pointee,
      bytes,
      at,
    });
  }
  if pointee == Kind::ScriptContextSlotFlags {
    // The worker takes the address of a pointer cell. Both slots stay live through the call.
    let pointer = laid.slots.len();
    laid.slots.push(0);
    return Ok(Passed::IndirectSlot { pointer, target: at });
  }
  Ok(Passed::Slot(at))
}

fn lay<'js>(ctx: &Ctx<'js>, native: &NativeInfo, args: &[Value<'js>]) -> rquickjs::Result<Laid<'js>> {
  let fail = |message: String| Exception::throw_type(ctx, &message);
  let mut arguments = args.iter();
  let mut laid = Laid::default();
  for parameter in native.params {
    let name = parameter.name;
    let arg = if takes(parameter) { arguments.next() } else { None };
    let given = arg.filter(|arg| !arg.is_null() && !arg.is_undefined());
    if let Some(output) = parameter.param.managed_output() {
      laid.written.push(Written::Managed);
      laid.passed.push(Passed::Managed(output));
      continue;
    }
    let passed = match (parameter.param, given) {
      // What a command writes always has somewhere to go, so the script gets as many values every time: only a
      // reference the command reads and no more is zero for `null`.
      (Param::Reference { pointee, bytes, access }, given)
        if given.is_some() || !parameter.nullable || access != Access::In =>
      {
        lay_reference(ctx, native, name, (pointee, bytes, access), given, &mut laid)?
      }
      (Param::ByteBufferOut { length_parameter }, _) => {
        let index = laid.byte_buffers.len();
        laid
          .byte_buffers
          .push(byte_buffer(ctx, native.params, length_parameter, args)?);
        laid.written.push(Written::ByteBuffer(index));
        Passed::ByteBuffer(index)
      }
      (_, None) if parameter.nullable => Passed::Zero,
      (Param::Value(Kind::CancellationToken), None) => Passed::Zero,
      (Param::Value(Kind::CancellationToken), Some(signal)) => {
        laid.sources.push(token::source(ctx, name, signal)?);
        Passed::Token(laid.sources.len() - 1)
      }
      (Param::InputRecord(record), given) => {
        let given = given.ok_or_else(|| fail(format!("{}: {name} is missing", native.name)))?;
        let index = laid.input_records.len();
        laid
          .input_records
          .push(ParsedInputRecord::parse(ctx, name, record, given)?);
        Passed::InputRecord(index)
      }
      (Param::ShapeTestEntityList, given) => {
        let given = given.ok_or_else(|| fail(format!("{}: {name} is missing", native.name)))?;
        laid
          .entity_lists
          .push(marshal::shape_test_entity_list(ctx, name, given)?);
        Passed::EntityList(laid.entity_lists.len() - 1)
      }
      (Param::Value(kind), given) => lay_value(ctx, native, name, kind, given, &mut laid.values)?,
      (Param::EntityReference, given) => lay_entity_reference(name, given, &mut laid.entity_handles)?,
      (Param::PackedHash32Array, given) => lay_hash32_array(ctx, name, given, &mut laid.hash_arrays)?,
      (Param::SpecialAbilitySlot | Param::ScopedRecordSlot, given) => {
        lay_two_slot_index(ctx, name, given, &mut laid.values)?
      }
      (Param::Text, given) => {
        let text = given.and_then(Value::as_string).and_then(|text| text.to_string().ok());
        let text = text.and_then(|text| CString::new(text).ok());
        laid
          .texts
          .push(text.ok_or_else(|| fail(format!("{name}: expected a string")))?);
        Passed::Text(laid.texts.len() - 1)
      }
      (Param::Pointer | Param::Reference { .. } | Param::CombatContextOut, _) => {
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

fn resolve_entity_references(ctx: &Ctx<'_>, handles: &[Entity]) -> rquickjs::Result<SmallVec<[EntityReference; 1]>> {
  handles
    .iter()
    .copied()
    .map(|entity| {
      // SAFETY: scripts call this on the game's script thread. All JavaScript arguments have been converted, and
      // the resolved pointer is used only by this native before returning to the script.
      unsafe { EntityReference::resolve(entity) }.map_err(|error| Exception::throw_message(ctx, &error.to_string()))
    })
    .collect()
}

fn call<'js>(ctx: &Ctx<'js>, native: &'static NativeInfo, args: &[Value<'js>]) -> rquickjs::Result<Value<'js>> {
  run(ctx, native, args, |ret, left| {
    let result = native.ret.map(|kind| marshal::from_cells(ctx, kind, ret)).transpose()?;
    finish(ctx, result, left)
  })
}

/// The cells the command returns for what a script passed: of a command that writes through no reference.
pub(crate) fn returned<'js>(
  ctx: &Ctx<'js>,
  native: &'static NativeInfo,
  args: &[Value<'js>],
) -> rquickjs::Result<Cells> {
  run(ctx, native, args, |ret, _| Ok(ret.clone()))
}

/// What a call leaves beside the cells it returned: what the command wrote, and where.
struct Left<'a, 'js> {
  slots: &'a mut [u64],
  written: &'a [Written],
  byte_buffers: &'a [TypedArray<'js, u8>],
  snapshot: Option<ManagedSnapshot>,
}

/// Calls the command, and has `give` make of it what the caller wants: of the cells it returned, and of what it
/// wrote.
fn run<'js, R>(
  ctx: &Ctx<'js>,
  native: &'static NativeInfo,
  args: &[Value<'js>],
  give: impl FnOnce(&Cells, Left<'_, 'js>) -> rquickjs::Result<R>,
) -> rquickjs::Result<R> {
  let expected = native.params.iter().filter(|parameter| takes(parameter)).count();
  if args.len() > expected {
    let message = format!("{} takes {expected} argument(s), not {}", native.name, args.len());
    return Err(Exception::throw_type(ctx, &message));
  }
  let mut laid = lay(ctx, native, args)?;
  let slots = aligned_slots(&mut laid.slots, laid.slot_alignment);

  let strings: SmallVec<[VmString<'_>; 2]> = laid.texts.iter().map(|text| VmString::new(text)).collect();
  let prepared: SmallVec<[_; 1]> = laid.input_records.iter().map(ParsedInputRecord::prepare).collect();
  let records: SmallVec<[_; 1]> = prepared.iter().map(vi_natives::PreparedInputRecord::cells).collect();
  let entity_references = resolve_entity_references(ctx, &laid.entity_handles)?;
  // Nothing grows from here on, so the strings, records and slots stay in place through the call.
  let slot_base = slots.as_mut_ptr();
  let mut cells = Cells::new();
  let mut managed_storage = ManagedStorage::default();
  let mut managed_kind = None;
  for passed in &laid.passed {
    match *passed {
      Passed::Cells(at, count) => cells.extend_from_slice(&laid.values[at..at + count]),
      Passed::Text(index) => cells.push(strings[index].as_cell()),
      Passed::InputRecord(index) => cells.push(records[index].as_ptr() as u64),
      Passed::EntityList(index) => cells.push(laid.entity_lists[index].as_ptr() as u64),
      Passed::EntityReference(index) => cells.push(entity_references[index].as_ptr() as u64),
      Passed::PackedHash32Array(index) => cells.push(laid.hash_arrays[index].as_ptr() as u64),
      Passed::Slot(at) => cells.push(slot_base.wrapping_add(at) as u64),
      Passed::Token(index) => cells.push(laid.sources[index].token().cell()),
      Passed::IndirectSlot { pointer, target } => {
        slots[pointer] = slot_base.wrapping_add(target) as u64;
        cells.push(slot_base.wrapping_add(pointer) as u64);
      }
      Passed::ByteBuffer(index) => {
        let bytes = laid.byte_buffers[index]
          .as_raw()
          .ok_or_else(|| Exception::throw_type(ctx, "Native output byte buffer is detached"))?;
        cells.push(bytes.as_ptr().cast::<u8>() as u64);
      }
      Passed::Managed(kind) => {
        if managed_kind.replace(kind).is_some() {
          return Err(Exception::throw_message(
            ctx,
            "Multiple managed outputs in one call are unsupported",
          ));
        }
        cells.push(managed_storage.as_mut_ptr() as u64);
      }
      Passed::Zero => cells.push(0),
    }
  }
  let mut ret = Cells::from_elem(0, native.ret.map_or(0, Kind::cells));
  let began = meter::calling();
  let invoke = |cells: &mut [u64], ret: &mut [u64]| {
    // SAFETY: the cells are laid out as the prototype says. The pointed-to values stay live through the native,
    // and managed output calls run inside the host's scope on the script thread.
    unsafe { vi_natives::invoke(native.hash, cells, ret) };
  };
  let snapshot = if let Some(kind) = managed_kind {
    vi_natives::with_managed_output(kind, || {
      invoke(&mut cells, &mut ret);
      if ret.first() == Some(&0) {
        return Ok(None);
      }
      // SAFETY: the output stays on the native stack and the host keeps its references live during this copy.
      unsafe { managed_storage.copy_from_vm(kind) }.map(Some)
    })
    .ok_or_else(|| Exception::throw_message(ctx, "Managed native output is unavailable on this script thread"))?
    .map_err(|error| Exception::throw_message(ctx, &error.to_string()))?
  } else {
    invoke(&mut cells, &mut ret);
    None
  };
  meter::called(native, began);
  let left = Left {
    slots,
    written: &laid.written,
    byte_buffers: &laid.byte_buffers,
    snapshot,
  };
  give(&ret, left)
}

/// What a script gets of a call: the command's result, and what it wrote through references.
fn finish<'js>(ctx: &Ctx<'js>, result: Option<Value<'js>>, left: Left<'_, 'js>) -> rquickjs::Result<Value<'js>> {
  let Left {
    slots,
    written,
    byte_buffers,
    mut snapshot,
  } = left;
  let undefined = Value::new_undefined(ctx.clone());
  if written.is_empty() {
    return Ok(result.unwrap_or(undefined));
  }
  for written in written {
    // The handler wrote that many bytes: what is above them in the cell is not the value's.
    if let Written::Slot { bytes, at, .. } = *written
      && bytes < 8
    {
      slots[at] &= (1 << (bytes * 8)) - 1;
    }
  }
  let written_count = written.len();
  let mut written = written.iter().map(|written| match *written {
    Written::Slot { kind, at, .. } => marshal::from_cells(ctx, kind, &slots[at..]),
    Written::ByteBuffer(index) => Ok(byte_buffers[index].clone().into_value()),
    Written::Managed => snapshot
      .take()
      .map_or_else(|| Ok(Value::new_null(ctx.clone())), |result| result.into_js(ctx)),
  });
  // The one value of a command that gives nothing else is that value, not an array of it.
  if result.is_none() && written_count == 1 {
    return written.next().unwrap_or(Ok(undefined));
  }
  let returned = Array::new(ctx.clone())?;
  for (index, value) in result.map(Ok).into_iter().chain(written).enumerate() {
    returned.set(index, value?)?;
  }
  Ok(returned.into_value())
}
