//! `unsafe`: copies a managed native result while the host's GC scope is active.

#![allow(unsafe_code)]

use std::{fmt, slice};

use rquickjs::{Array, Ctx, Object, Value};
use vi_natives::signature::Value as Kind;

use crate::marshal;

pub(super) struct FactionTrace {
  key: u32,
  related_entity: [u64; 2],
  trace_type: u32,
  entry_ids: Vec<i32>,
  position: [f32; 3],
  value56: f32,
  value60: f32,
  flag64: bool,
  flag65: bool,
  elapsed_ticks68: i32,
  elapsed_ticks72: i32,
  dword76: u32,
  byte80: u8,
}

#[derive(Debug)]
pub(super) enum CopyError {
  MissingObject,
  InvalidArray,
  Allocation,
}

impl fmt::Display for CopyError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(match self {
      Self::MissingObject => "Faction trace native returned success without an object",
      Self::InvalidArray => "Faction trace native returned an invalid entry ID array",
      Self::Allocation => "Could not allocate the faction trace entry ID copy",
    })
  }
}

impl FactionTrace {
  /// # Safety
  /// The address came from a successful faction trace call. The host keeps the object and children live
  /// throughout the copy.
  pub(super) unsafe fn copy_from_vm(address: u64) -> Result<Self, CopyError> {
    if address == 0 {
      return Err(CopyError::MissingObject);
    }
    let object = address as *const u8;
    // SAFETY: Build 1.0.2.1 worker 0x142081F90 writes these fields into type 0x3A3787CB7465F00C.
    unsafe {
      Ok(Self {
        key: field(object, 8),
        related_entity: field(object, 12),
        trace_type: field(object, 28),
        entry_ids: copy_entries(field(object, 32))?,
        position: field(object, 40),
        value56: field(object, 56),
        value60: field(object, 60),
        flag64: field::<u8>(object, 64) != 0,
        flag65: field::<u8>(object, 65) != 0,
        elapsed_ticks68: field(object, 68),
        elapsed_ticks72: field(object, 72),
        dword76: field(object, 76),
        byte80: field(object, 80),
      })
    }
  }

  pub(super) fn into_js<'js>(self, ctx: &Ctx<'js>) -> rquickjs::Result<Value<'js>> {
    let record = Object::new(ctx.clone())?;
    let entries = Array::new(ctx.clone())?;
    for (index, id) in self.entry_ids.into_iter().enumerate() {
      entries.set(index, id)?;
    }
    let position = Object::new(ctx.clone())?;
    let [x, y, z] = self.position;
    position.set("x", x)?;
    position.set("y", y)?;
    position.set("z", z)?;
    record.set("key", self.key)?;
    record.set(
      "relatedEntity",
      marshal::from_cells(
        ctx,
        Kind::Opaque {
          name: "entity",
          cells: 2,
        },
        &self.related_entity,
      )?,
    )?;
    record.set("traceType", self.trace_type)?;
    record.set("entryIds", entries)?;
    record.set("position", position)?;
    record.set("value56", self.value56)?;
    record.set("value60", self.value60)?;
    record.set("flag64", self.flag64)?;
    record.set("flag65", self.flag65)?;
    record.set("elapsedTicks68", self.elapsed_ticks68)?;
    record.set("elapsedTicks72", self.elapsed_ticks72)?;
    record.set("dword76", self.dword76)?;
    record.set("byte80", self.byte80)?;
    Ok(record.into_value())
  }
}

/// # Safety
/// The field is readable and initialized with a bit pattern valid for `T`.
unsafe fn field<T: Copy>(object: *const u8, offset: usize) -> T {
  // SAFETY: the caller vouches for the bounds and representation.
  unsafe { object.add(offset).cast::<T>().read_unaligned() }
}

/// # Safety
/// A non-null array is the live array written by the faction trace native.
unsafe fn copy_entries(array: *const u8) -> Result<Vec<i32>, CopyError> {
  if array.is_null() {
    return Ok(Vec::new());
  }
  // SAFETY: 0x1451A4400 on build 1.0.2.1 writes this header. 0x140E5EEE0 appends 4-byte entries at +0x28 for this
  // native.
  let (count, capacity, stride, flags): (u32, u32, u32, u8) =
    unsafe { (field(array, 8), field(array, 12), field(array, 16), field(array, 20)) };
  if count > capacity || stride != 4 || flags & 1 != 0 {
    return Err(CopyError::InvalidArray);
  }
  let count = count as usize;
  let mut entries = Vec::new();
  entries.try_reserve_exact(count).map_err(|_| CopyError::Allocation)?;
  // SAFETY: the aligned VM array has `count` initialized 4-byte entries in its inline payload.
  let source = unsafe { slice::from_raw_parts(array.add(40).cast::<i32>(), count) };
  entries.extend_from_slice(source);
  Ok(entries)
}
