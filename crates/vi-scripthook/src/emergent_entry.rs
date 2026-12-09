//! `unsafe`: uses the game's script lock and reads a live emergent table while it is held.

#![allow(unsafe_code)]

use std::{mem, sync::OnceLock};

use vi_core::{pe::ImageView, vm};
use vi_natives::EmergentEntryUnavailable;

use crate::script_lock::ScriptLock;

type FindTable = unsafe extern "win64" fn(u32) -> *const u8;

struct Tables {
  lock: ScriptLock,
  find: FindTable,
}

static TABLES: OnceLock<Tables> = OnceLock::new();

pub(crate) fn register(base: usize, image: &ImageView<'_>, handler: Option<u32>) {
  let Some(rvas) = vm::indexed_emergent_table(image).filter(|rvas| Some(rvas.handler) == handler) else {
    tracing::warn!("indexed emergent entry lookup is unavailable on this image");
    return;
  };
  // SAFETY: the verified image contains these routines and the binder uses this script lock.
  let tables = unsafe {
    Tables {
      lock: ScriptLock::new(
        base + rvas.lock as usize,
        base + rvas.try_lock as usize,
        base + rvas.unlock as usize,
      ),
      find: mem::transmute::<usize, FindTable>(base + rvas.lookup as usize),
    }
  };
  if TABLES.set(tables).is_err() {
    tracing::warn!("indexed emergent table lookup is already registered");
    return;
  }
  // SAFETY: the scope checks the active table and holds the same lock as the verified, reentrant binder.
  if let Err(error) = unsafe { vi_natives::set_emergent_entry_scope(with_entry) } {
    tracing::warn!(%error, "indexed emergent entry scope registration rejected");
  }
}

fn with_entry(key: u32, index: u32, call: &mut dyn FnMut()) -> Result<(), EmergentEntryUnavailable> {
  let tables = TABLES.get().ok_or(EmergentEntryUnavailable)?;
  let _guard = tables.lock.try_acquire().ok_or(EmergentEntryUnavailable)?;
  // SAFETY: the binder 0x144469A90 holds the same script lock around the lookup via its worker.
  let table = unsafe { (tables.find)(key) };
  if table.is_null() {
    return Ok(());
  }
  // SAFETY: the locked table is live. Build 1.0.2.1 spatial search 0x1435F1CB0 reads this key and count.
  let (actual_key, count) = unsafe { (table.add(0xBE0).cast::<u32>().read(), table.add(4).cast::<u32>().read()) };
  if actual_key == key && index < count {
    call();
  }
  Ok(())
}
