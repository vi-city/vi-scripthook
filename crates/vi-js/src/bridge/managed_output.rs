//! `unsafe`: copies live VM arrays before the host closes the native output scope.

#![allow(unsafe_code)]

use std::{cell::UnsafeCell, fmt, slice};

use rquickjs::{Array, Ctx, Exception, Object, Value};
use vi_natives::signature::{ManagedOutput, Value as Kind};

use super::{
  Passed,
  faction_trace::FactionTrace,
  gamer_details::GamerDetails,
  network_entry_group_details::NetworkEntryGroupDetails,
  network_record_details::NetworkRecordDetails,
  outfit_counts::{OutfitCounts, outfit_counters},
};
use crate::marshal;

pub(super) fn lay(
  ctx: &Ctx<'_>,
  output: ManagedOutput,
  name: &str,
  value: Option<&Value<'_>>,
) -> rquickjs::Result<Passed> {
  let counters = match output {
    ManagedOutput::OutfitCounts => outfit_counters(ctx, name, value)?,
    _ => [0; 4],
  };
  Ok(Passed::Managed { output, counters })
}

#[repr(C, align(16))]
#[derive(Default)]
pub(super) struct ManagedStorage(UnsafeCell<[u64; vi_natives::NetworkEntryGroupDetails::CELL_COUNT]>);

impl ManagedStorage {
  pub(super) fn as_mut_ptr(&self) -> *mut u64 {
    self.0.get().cast()
  }

  pub(super) fn set_outfit_counters(&mut self, counters: [u32; 4]) {
    self.0.get_mut()[..3].copy_from_slice(vi_natives::OutfitCollectionCounts::new(counters).cells());
  }

  pub(super) fn snapshot(
    &self,
    ctx: &Ctx<'_>,
    kind: ManagedOutput,
    call: impl FnOnce() -> bool,
  ) -> rquickjs::Result<Option<ManagedSnapshot>> {
    vi_natives::with_managed_output(kind, || {
      match kind {
        ManagedOutput::GamerDetails => self.snapshot_gamer(call),
        ManagedOutput::NetworkRecordDetails => self.snapshot_network_record(call),
        ManagedOutput::NetworkEntryGroupDetails => self.snapshot_network_group(call),
        _ => {
          if !call() && kind != ManagedOutput::OutfitCounts {
            return Ok(None);
          }
          // SAFETY: the call completed and the host keeps the record's references live until the copy returns.
          unsafe { self.copy_from_vm(kind) }.map(Some)
        }
      }
    })
    .ok_or_else(|| Exception::throw_message(ctx, "Managed native output is unavailable on this script thread"))?
    .map_err(|error| Exception::throw_message(ctx, &error.to_string()))
  }

  fn snapshot_gamer(&self, call: impl FnOnce() -> bool) -> Result<Option<ManagedSnapshot>, CopyError> {
    let destination = self.as_mut_ptr() as u64 + vi_natives::GamerDetails::DISPLAY_NAME_OFFSET;
    let (_, name) = vi_natives::with_gamer_name_capture(destination, call);
    // SAFETY: the call completed and the scalar slots are owned by this stack allocation.
    let cells = unsafe { &*self.0.get() };
    GamerDetails::copy(cells, name).map(|details| details.map(ManagedSnapshot::GamerDetails))
  }

  fn snapshot_network_record(&self, call: impl FnOnce() -> bool) -> Result<Option<ManagedSnapshot>, CopyError> {
    let first = self.as_mut_ptr() as u64 + vi_natives::NetworkRecordDetails::FIRST_TEXT_OFFSET;
    let (_, texts) = vi_natives::with_native_text_capture(first, call);
    // SAFETY: the call completed and the scalar slots are owned by this stack allocation.
    let cells = unsafe { &*self.0.get() };
    NetworkRecordDetails::copy(cells, texts).map(|record| Some(ManagedSnapshot::NetworkRecordDetails(record)))
  }

  fn snapshot_network_group(&self, call: impl FnOnce() -> bool) -> Result<Option<ManagedSnapshot>, CopyError> {
    let (found, text) = vi_natives::with_network_group_text(self.as_mut_ptr() as u64, call);
    if !found {
      return Ok(None);
    }
    // SAFETY: the serializer completed and the managed scope still roots its array.
    unsafe { NetworkEntryGroupDetails::copy_from_vm(&*self.0.get(), text) }
      .map(|record| Some(ManagedSnapshot::NetworkEntryGroupDetails(record)))
  }

  /// # Safety
  /// The storage came from the selected native. Its pointers are still live in the host's scope. On a miss,
  /// only the initialized outfit counting record can be copied.
  unsafe fn copy_from_vm(&self, kind: ManagedOutput) -> Result<ManagedSnapshot, CopyError> {
    // SAFETY: the native completed on this thread and no call can write to the record during this borrow.
    let cells = unsafe { &*self.0.get() };
    match kind {
      // SAFETY: the first cell of the successful faction trace output contains the rooted object.
      ManagedOutput::FactionTrace => unsafe { FactionTrace::copy_from_vm(cells[0]) }.map(ManagedSnapshot::Faction),
      // SAFETY: the 128-byte output holds three live arrays, verified in serializer 0x142E88E50.
      ManagedOutput::CombatContext => unsafe { CombatContext::copy_from_vm(cells) }.map(ManagedSnapshot::Combat),
      // SAFETY: the first three cells are the live DWORD arrays published by 0x143E94B90.
      ManagedOutput::VariantRegistry => {
        unsafe { DwordGroups::copy([cells[0], cells[1], cells[2]]) }.map(ManagedSnapshot::VariantRegistry)
      }
      // SAFETY: the call either published the rooted item list or left the zeroed cell and seed counters intact.
      ManagedOutput::OutfitCounts => {
        unsafe { OutfitCounts::copy_from_vm([cells[0], cells[1], cells[2]]) }.map(ManagedSnapshot::OutfitCounts)
      }
      ManagedOutput::GamerDetails => Err(CopyError::MissingGamerName),
      ManagedOutput::NetworkRecordDetails => Err(CopyError::MissingNetworkRecordText),
      ManagedOutput::NetworkEntryGroupDetails => Err(CopyError::MissingNetworkGroupText),
    }
  }
}

pub(super) enum ManagedSnapshot {
  Faction(FactionTrace),
  Combat(CombatContext),
  VariantRegistry(DwordGroups),
  OutfitCounts(OutfitCounts),
  GamerDetails(GamerDetails),
  NetworkRecordDetails(NetworkRecordDetails),
  NetworkEntryGroupDetails(NetworkEntryGroupDetails),
}

impl ManagedSnapshot {
  pub(super) fn into_js<'js>(self, ctx: &Ctx<'js>) -> rquickjs::Result<Value<'js>> {
    match self {
      Self::Faction(result) => result.into_js(ctx),
      Self::Combat(result) => result.into_js(ctx),
      Self::OutfitCounts(result) => result.into_js(ctx),
      Self::GamerDetails(result) => result.into_js(ctx),
      Self::NetworkRecordDetails(result) => result.into_js(ctx),
      Self::NetworkEntryGroupDetails(result) => result.into_js(ctx),
      Self::VariantRegistry(groups) => {
        let result = Object::new(ctx.clone())?;
        groups.write_fields(ctx, &result, ["entries0", "entries8", "entries16"])?;
        Ok(result.into_value())
      }
    }
  }
}

#[derive(Debug)]
pub(super) enum CopyError {
  MissingFactionTrace,
  MissingGamerName,
  MissingNetworkRecordText,
  MissingNetworkGroupText,
  InvalidArray,
  Allocation,
}

impl fmt::Display for CopyError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(match self {
      Self::MissingFactionTrace => "Faction trace native returned success without an object",
      Self::MissingGamerName => "Gamer details were written without a captured display name",
      Self::MissingNetworkRecordText => "Network record details were written without all five captured texts",
      Self::MissingNetworkGroupText => "Network entry group details were written without matching text captures",
      Self::InvalidArray => "Managed native returned an invalid array layout",
      Self::Allocation => "Could not allocate the managed native output copy",
    })
  }
}

const WORD_OFFSETS: [usize; 20] = [
  12, 16, 28, 32, 36, 44, 48, 52, 56, 60, 64, 68, 72, 96, 100, 112, 116, 120, 124, 125,
];

pub(super) struct CombatContext {
  position: [u64; 2],
  mode: i32,
  scalars: [f32; 2],
  words: [u32; WORD_OFFSETS.len()],
  groups: DwordGroups,
}

impl CombatContext {
  /// # Safety
  /// The cells hold the successful serializer output and keep its three VM arrays live.
  unsafe fn copy_from_vm(cells: &[u64]) -> Result<Self, CopyError> {
    let dword = |offset: usize| (cells[offset / 8] >> (offset % 8 * 8)) as u32;
    // SAFETY: build 1.0.2.1 type 0x89C190AC1B5F4408 traces only the three array slots in this record.
    let groups = unsafe { DwordGroups::copy([cells[10], cells[11], cells[13]])? };
    Ok(Self {
      position: [cells[0], cells[1]],
      mode: dword(24) as i32,
      scalars: [20, 40].map(|offset| f32::from_bits(dword(offset))),
      words: WORD_OFFSETS.map(|offset| {
        if offset >= 124 {
          dword(offset) & 0xff
        } else {
          dword(offset)
        }
      }),
      groups,
    })
  }

  fn into_js<'js>(self, ctx: &Ctx<'js>) -> rquickjs::Result<Value<'js>> {
    let result = Object::new(ctx.clone())?;
    result.set("position", marshal::from_cells(ctx, Kind::Vector3, &self.position)?)?;
    result.set("mode", self.mode)?;
    result.set("scalar20", self.scalars[0])?;
    result.set("scalar40", self.scalars[1])?;
    let words = Object::new(ctx.clone())?;
    for (offset, value) in WORD_OFFSETS.into_iter().zip(self.words) {
      words.set(offset as u32, f64::from(value))?;
    }
    result.set("words", words)?;
    self
      .groups
      .write_fields(ctx, &result, ["entries80", "entries88", "entries104"])?;
    Ok(result.into_value())
  }
}

pub(super) struct DwordGroups([Vec<u32>; 3]);

impl DwordGroups {
  /// # Safety
  /// Each nonzero cell is a live VM array of pointer-free DWORDs.
  unsafe fn copy([first, second, third]: [u64; 3]) -> Result<Self, CopyError> {
    // SAFETY: the caller vouches for the three array references.
    unsafe {
      Ok(Self([
        copy_array(first as *const u8)?,
        copy_array(second as *const u8)?,
        copy_array(third as *const u8)?,
      ]))
    }
  }

  fn write_fields<'js>(self, ctx: &Ctx<'js>, result: &Object<'js>, names: [&str; 3]) -> rquickjs::Result<()> {
    for (name, group) in names.into_iter().zip(self.0) {
      let entries = Array::new(ctx.clone())?;
      for (index, entry) in group.into_iter().enumerate() {
        entries.set(index, f64::from(entry))?;
      }
      result.set(name, entries)?;
    }
    Ok(())
  }
}

/// # Safety
/// The field is readable and initialized with a valid value of `T`.
pub(super) unsafe fn field<T: Copy>(object: *const u8, offset: usize) -> T {
  // SAFETY: the caller vouches for the bounds and representation.
  unsafe { object.add(offset).cast::<T>().read_unaligned() }
}

/// # Safety
/// A non-null pointer is a live VM array with initialized pointer-free elements whose ABI matches `T`.
pub(super) unsafe fn copy_array<T: Copy>(array: *const u8) -> Result<Vec<T>, CopyError> {
  if array.is_null() {
    return Ok(Vec::new());
  }
  // SAFETY: 0x1451A4400 on build 1.0.2.1 initializes the count, capacity, stride and element flags.
  let (count, capacity, stride, flags): (u32, u32, u32, u8) =
    unsafe { (field(array, 8), field(array, 12), field(array, 16), field(array, 20)) };
  if count > capacity || stride as usize != size_of::<T>() || flags & 1 != 0 {
    return Err(CopyError::InvalidArray);
  }
  let count = count as usize;
  let mut elements = Vec::new();
  elements.try_reserve_exact(count).map_err(|_| CopyError::Allocation)?;
  // SAFETY: the VM array holds count initialized elements of the promised layout at +0x28.
  let source = unsafe { slice::from_raw_parts(array.add(40).cast::<T>(), count) };
  elements.extend_from_slice(source);
  Ok(elements)
}
