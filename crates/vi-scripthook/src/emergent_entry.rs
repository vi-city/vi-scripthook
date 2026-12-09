//! `unsafe`: uses the game's script lock and reads a live emergent table while it is held.

#![allow(unsafe_code)]

use std::{mem, sync::OnceLock};

use vi_core::{pe::ImageView, vm};
use vi_natives::EmergentEntryUnavailable;

type TryLock = unsafe extern "win64" fn(usize) -> u8;
type Unlock = unsafe extern "win64" fn(usize);
type FindTable = unsafe extern "win64" fn(u32) -> *const u8;

struct Tables {
  lock: usize,
  try_lock: TryLock,
  unlock: Unlock,
  find: FindTable,
}

struct Guard(&'static Tables);

impl Drop for Guard {
  fn drop(&mut self) {
    // SAFETY: this thread acquired a level of the game's script lock before making the guard.
    unsafe { (self.0.unlock)(self.0.lock) };
  }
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
      lock: base + rvas.lock as usize,
      try_lock: mem::transmute::<usize, TryLock>(base + rvas.try_lock as usize),
      unlock: mem::transmute::<usize, Unlock>(base + rvas.unlock as usize),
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
  if !crate::native_scope::in_tick() {
    return Err(EmergentEntryUnavailable);
  }
  // SAFETY: the current game script thread has engine TLS. The verified try-acquire never waits.
  if unsafe { (tables.try_lock)(tables.lock) } == 0 {
    return Err(EmergentEntryUnavailable);
  }
  let _guard = Guard(tables);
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
