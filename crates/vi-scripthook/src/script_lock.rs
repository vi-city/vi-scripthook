//! `unsafe`: the game's reentrant script-lock routines are called through pointers.

#![allow(unsafe_code)]

use std::mem;

type TryLock = unsafe extern "win64" fn(usize) -> u8;
type Unlock = unsafe extern "win64" fn(usize);

pub(crate) struct ScriptLock {
  address: usize,
  try_lock: TryLock,
  unlock: Unlock,
}

pub(crate) struct Guard<'a>(&'a ScriptLock);

impl ScriptLock {
  /// # Safety
  /// These are the verified lock address and routines, within a game image that stays mapped.
  pub(crate) unsafe fn new(address: usize, try_lock: usize, unlock: usize) -> Self {
    // SAFETY: the caller verified the two function addresses and their ABIs.
    unsafe {
      Self {
        address,
        try_lock: mem::transmute::<usize, TryLock>(try_lock),
        unlock: mem::transmute::<usize, Unlock>(unlock),
      }
    }
  }

  pub(crate) fn try_acquire(&self) -> Option<Guard<'_>> {
    if !crate::native_scope::in_tick() {
      return None;
    }
    // SAFETY: the script tick has the game's TLS and the verified try-acquire never waits.
    if unsafe { (self.try_lock)(self.address) } == 0 {
      return None;
    }
    Some(Guard(self))
  }

  /// # Safety
  /// The address is a live instance of the game's lock type with the same ABI.
  pub(crate) unsafe fn at(&self, address: usize) -> Self {
    Self {
      address,
      try_lock: self.try_lock,
      unlock: self.unlock,
    }
  }
}

impl Drop for Guard<'_> {
  fn drop(&mut self) {
    // SAFETY: this thread successfully acquired one level of the lock before constructing the guard.
    unsafe { (self.0.unlock)(self.0.address) };
  }
}
