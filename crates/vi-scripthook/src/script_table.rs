//! Uses the verified serializer routines and the script table binders' lock.

#![allow(unsafe_code)]

use std::{mem, sync::OnceLock};

use vi_core::{
  pe::ImageView,
  script_table::{self, Column, PAGE_BYTES, TableKey},
  vm,
};
use vi_natives::script_table::{self as api, CopyError};
use vi_process::memory;

use crate::script_lock::ScriptLock;

type Serializer = unsafe extern "win64" fn() -> usize;
type FindComponent = unsafe extern "win64" fn(usize, u64) -> usize;

struct Tables {
  lock: ScriptLock,
  pool: usize,
  serializer: Serializer,
  find: FindComponent,
}

static TABLES: OnceLock<Tables> = OnceLock::new();

pub(crate) fn register(base: usize, image: &ImageView<'_>, copy: Option<u32>, copy_if_available: Option<u32>) {
  let Some(tables) = Tables::from_image(base, image, copy.zip(copy_if_available)) else {
    tracing::warn!("script table lookup is unavailable on this image");
    return;
  };
  if TABLES.set(tables).is_err() {
    tracing::warn!("script table lookup was registered already");
    return;
  }
  if let Err(error) = api::set_reader(copy_entry) {
    tracing::warn!(%error, "script table reader registration rejected");
  }
}

impl Tables {
  fn from_image(base: usize, image: &ImageView<'_>, handlers: Option<(u32, u32)>) -> Option<Self> {
    let rvas = script_table::routines(image).filter(|rvas| Some((rvas.copy, rvas.copy_if_available)) == handlers)?;
    let (try_lock, unlock) = vm::script_lock_routines(image)?;
    // SAFETY: the image fingerprints identify both binders' script lock and the serializer ABIs.
    Some(unsafe {
      Self {
        lock: ScriptLock::new(
          base + vm::SCRIPT_LOCK as usize,
          base + try_lock as usize,
          base + unlock as usize,
        ),
        pool: base + rvas.pool as usize,
        serializer: mem::transmute::<usize, Serializer>(base + rvas.serializer as usize),
        find: mem::transmute::<usize, FindComponent>(base + rvas.component_by_hash as usize),
      }
    })
  }

  /// The allocator at 0x140117550 keeps its high-water slot, arena and flags at +2, +8 and +0x10.
  fn page(&self, id: u16, key: Option<TableKey>, into: &mut [u8; PAGE_BYTES]) -> Option<()> {
    let next = u16::from_le_bytes(read(self.pool + 2)?);
    if id >= next {
      return None;
    }
    let flags_at = pointer(self.pool + 0x10)?.checked_add(usize::from(id) * 2)?;
    let flags = u16::from_le_bytes(read(flags_at)?);
    if !key.map_or(flags & 1 != 0, |key| key.matches_page_flags(flags)) {
      return None;
    }
    let page = pointer(self.pool + 8)?.checked_add(usize::from(id) * PAGE_BYTES)?;
    memory::read(page, into).then_some(())
  }

  fn component(&self, serializer: usize, hash: u64) -> Result<Option<(Column, u16)>, CopyError> {
    // SAFETY: the table's lock is held on the script tick, and the serializer came from its current TLS slot.
    let registration = unsafe { (self.find)(serializer, hash) };
    if registration == 0 {
      return Ok(None);
    }
    let (column, descriptor) = registration_fields(registration).ok_or(CopyError::Unavailable)?;
    // 0x143CDBA50 copies the reflected size at +0x70. A GC layout of (size << 3) | 1 has no references.
    let bytes = read(descriptor.checked_add(0x70).ok_or(CopyError::UnsupportedComponent)?)
      .map(u16::from_le_bytes)
      .ok_or(CopyError::UnsupportedComponent)?;
    let gc = read(descriptor.checked_add(8).ok_or(CopyError::UnsupportedComponent)?).map(u64::from_le_bytes);
    if descriptor == 0 || descriptor & 7 != 0 || gc != Some(u64::from(bytes) << 3 | 1) {
      return Err(CopyError::UnsupportedComponent);
    }
    Ok(Some((column, bytes)))
  }
}

fn copy_entry(table_key: u64, index: u32, component_hash: u64) -> Result<Option<Vec<u8>>, CopyError> {
  let Some(key) = TableKey::from_cell(table_key) else {
    return Ok(None);
  };
  let tables = TABLES.get().ok_or(CopyError::Unavailable)?;
  let _guard = tables.lock.try_acquire().ok_or(CopyError::Unavailable)?;
  let mut page = [0; PAGE_BYTES];
  let Some(location) = tables
    .page(key.page(), Some(key), &mut page)
    .and_then(|()| key.location(&page))
  else {
    return Ok(None);
  };
  if tables.page(location.page, None, &mut page).is_none() {
    return Ok(None);
  }

  // SAFETY: ScriptLock::try_acquire ensures the active tick's game TLS is installed.
  let serializer = unsafe { (tables.serializer)() };
  if serializer == 0 {
    return Err(CopyError::Unavailable);
  }
  let Some((column, bytes)) = tables.component(serializer, component_hash)? else {
    return Ok(None);
  };
  if !location.present(&page, column.id, mask_column(serializer)) {
    return Ok(None);
  }
  let range = location.entry(&page, column.id, column.stride, index, bytes);
  Ok(range.map(|range| page[range].to_vec()))
}

fn mask_column(serializer: usize) -> Option<Column> {
  // 0x143CDB935 and 0x1444B59EF obtain the presence mask's registration from this serializer context.
  let context = pointer(serializer.checked_add(0xB030)?)?;
  let registration = pointer(context.checked_add(0x8890)?)?;
  registration_fields(registration).map(|(column, _)| column)
}

fn registration_fields(address: usize) -> Option<(Column, usize)> {
  // 0x141BD51B0 stores the ID, stride and descriptor at +8, +0xA and +0x18.
  let id = u16::from_le_bytes(read(address.checked_add(8)?)?);
  let stride = u16::from_le_bytes(read(address.checked_add(0xA)?)?);
  let descriptor = usize::from_le_bytes(read(address.checked_add(0x18)?)?);
  Some((Column { id, stride }, descriptor))
}

fn pointer(address: usize) -> Option<usize> {
  let pointer = usize::from_le_bytes(read(address)?);
  (pointer != 0).then_some(pointer)
}

fn read<const N: usize>(address: usize) -> Option<[u8; N]> {
  let mut bytes = [0; N];
  memory::read(address, &mut bytes).then_some(bytes)
}
