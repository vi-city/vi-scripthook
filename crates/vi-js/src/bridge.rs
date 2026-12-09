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

mod animation;
mod animation_command;
pub(crate) mod animation_component;
mod animation_record;
mod emergent_entry;
mod faction_trace;
mod gamer_details;
mod gps_request;
mod managed_input;
mod managed_output;
mod network_entry_group_details;
mod network_record_details;
mod outfit_counts;
mod result;
mod scoped_event;
mod script_field;
mod script_table;
mod spatial_record_query;
pub(crate) mod special;

use std::ffi::CString;

use managed_input::ManagedInput;
use managed_output::{ManagedSnapshot, ManagedStorage};
use result::finish;
use rquickjs::{Ctx, Exception, Function, Object, TypedArray, Value, function::Rest, qjs};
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
      None => match special::function(ctx, native.hash)? {
        Some(function) => (function, None),
        None => {
          let call = move |ctx: Ctx<'js>, args: Rest<Value<'js>>| call(&ctx, native, &args.0);
          (Function::new(ctx.clone(), call)?, None)
        }
      },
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
  ManagedInput,
  /// The address of a cell of the slots.
  Slot(usize),
  /// The token of one of the sources, as it is when the command is called.
  Token(usize),
  IndirectSlot {
    pointer: usize,
    target: usize,
  },
  ByteBuffer(usize),
  Managed {
    output: ManagedOutput,
    counters: [u32; 4],
  },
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
  managed_input: Option<Box<ManagedInput>>,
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
      | Param::Managed {
        access: Access::Out,
        ..
      }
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

fn lay_index(
  ctx: &Ctx<'_>,
  name: &str,
  given: Option<&Value<'_>>,
  cells: &mut Cells,
  max: u16,
  expected: &str,
) -> rquickjs::Result<Passed> {
  let slot = given
    .and_then(marshal::number)
    .filter(|slot| slot.fract() == 0.0 && (0.0..=f64::from(max)).contains(slot))
    .ok_or_else(|| Exception::throw_type(ctx, &format!("{name}: expected {expected}")))?;
  let at = cells.len();
  cells.push(slot as u64);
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
      laid.passed.push(managed_output::lay(ctx, output, name, given)?);
      laid.written.push(Written::Managed);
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
        lay_index(ctx, name, given, &mut laid.values, 1, "slot 0 or 1")?
      }
      (Param::NetworkEntryIndex, given) => lay_index(
        ctx,
        name,
        given,
        &mut laid.values,
        u16::MAX,
        "an unsigned 16-bit integer",
      )?,
      (kind @ (Param::AnimationData | Param::GpsRequest), given) => {
        ManagedInput::lay(ctx, kind, name, given, &mut laid.managed_input)?;
        Passed::ManagedInput
      }
      (Param::Text, given) => {
        laid.texts.push(marshal::native_string(ctx, name, given)?);
        Passed::Text(laid.texts.len() - 1)
      }
      (Param::Pointer | Param::Reference { .. } | Param::Managed { .. }, _) => {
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
  let indexed_entry = emergent_entry::selection(ctx, native.hash, args)?;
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
  let mut managed_input_slot = None;
  for passed in &laid.passed {
    match *passed {
      Passed::Cells(at, count) => cells.extend_from_slice(&laid.values[at..at + count]),
      Passed::Text(index) => cells.push(strings[index].as_cell()),
      Passed::InputRecord(index) => cells.push(records[index].as_ptr() as u64),
      Passed::EntityList(index) => cells.push(laid.entity_lists[index].as_ptr() as u64),
      Passed::EntityReference(index) => cells.push(entity_references[index].as_ptr() as u64),
      Passed::PackedHash32Array(index) => cells.push(laid.hash_arrays[index].as_ptr() as u64),
      Passed::ManagedInput => {
        managed_input_slot = Some(cells.len());
        cells.push(0);
      }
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
      Passed::Managed { output, counters } => {
        if managed_kind.replace(output).is_some() {
          return Err(Exception::throw_message(
            ctx,
            "Multiple managed outputs in one call are unsupported",
          ));
        }
        managed_storage.set_outfit_counters(counters);
        cells.push(managed_storage.as_mut_ptr() as u64);
      }
      Passed::Zero => cells.push(0),
    }
  }
  let mut ret = Cells::from_elem(0, native.ret.map_or(0, Kind::cells));
  let began = meter::calling();
  let invoke = |cells: &mut [u64], ret: &mut [u64]| {
    // SAFETY: the cells are laid out as the prototype says. The pointed-to values stay live through the native,
    // and the host's scopes keep managed values and indexed entries valid on the script thread.
    unsafe { vi_natives::invoke(native.hash, cells, ret) };
  };
  let managed_input = managed_input_slot.zip(laid.managed_input.as_deref());
  let snapshot = ManagedInput::with_argument(ctx, managed_input, &mut cells, |cells| {
    if let Some(kind) = managed_kind {
      return managed_storage.snapshot(ctx, kind, || {
        invoke(cells, &mut ret);
        ret.first() != Some(&0)
      });
    }
    spatial_record_query::with_volumes(ctx, &laid.input_records, || {
      emergent_entry::with_selection(ctx, indexed_entry, || invoke(cells, &mut ret))
    })?;
    Ok(None)
  })?;
  meter::called(native, began);
  let left = Left {
    slots,
    written: &laid.written,
    byte_buffers: &laid.byte_buffers,
    snapshot,
  };
  give(&ret, left)
}
