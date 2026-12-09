//! `unsafe`: where a thread's thread-local storage is, is read from its TEB.

#![allow(unsafe_code)]

use std::arch::asm;

use crate::memory;

/// Where the calling thread's block of thread-local storage is for the module the loader gave `index`: slot `index`
/// of the array its TEB points at. `None` where the thread has no such slot.
pub fn block(index: usize) -> Option<usize> {
  let slots: usize;
  // SAFETY: on x64 Windows `gs:[0x58]` is the TEB's ThreadLocalStoragePointer; reading it touches nothing else.
  unsafe {
    asm!("mov {}, gs:[0x58]", out(reg) slots, options(nostack, readonly, preserves_flags));
  }
  let mut block = [0; size_of::<usize>()];
  // The array is as long as the loader made it, which is not told here: a slot past its end is read as memory that
  // may not be there.
  let slot = slots.checked_add(index.checked_mul(size_of::<usize>())?)?;
  (slots != 0 && memory::read(slot, &mut block))
    .then(|| usize::from_le_bytes(block))
    .filter(|block| *block != 0)
}
