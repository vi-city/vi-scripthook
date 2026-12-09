//! `unsafe`: `VirtualAlloc`, `VirtualProtect` and `FlushInstructionCache` through FFI, and the write of what was
//! just allocated.

#![allow(unsafe_code)]

use std::{ops::Range, ptr};

use windows_sys::Win32::System::{
  Diagnostics::Debug::FlushInstructionCache,
  Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READ, PAGE_READWRITE, VirtualAlloc, VirtualProtect},
  Threading::GetCurrentProcess,
};

use crate::memory::{PAGE, Region};

/// Windows hands out memory at multiples of this.
const GRANULE: usize = 0x1_0000;

/// Puts `code`, at most a page of it, into memory of this process that may be run, somewhere in `within`, and
/// returns where: for code that must be near other code to be reached from it. The memory is never freed. `None`
/// where nothing in `within` is free.
pub fn place(code: &[u8], within: Range<usize>) -> Option<usize> {
  if code.len() > PAGE {
    return None;
  }
  let mut address = within.start.checked_next_multiple_of(GRANULE)?;
  while address.checked_add(PAGE)? <= within.end {
    let region = Region::at(address)?;
    if region.is_free() && region.end() >= address + PAGE {
      if let Some(placed) = place_at(code, address) {
        return Some(placed);
      }
      // Taken by another thread in between: the next place is tried.
      address += GRANULE;
    } else {
      address = region.end().max(address + 1).checked_next_multiple_of(GRANULE)?;
    }
  }
  None
}

fn place_at(code: &[u8], address: usize) -> Option<usize> {
  // SAFETY: the address is a free place of this process, or the allocation fails; the page is written while it is
  // this function's alone and made code after, and nothing runs it before it is returned.
  unsafe {
    let page = VirtualAlloc(address as *const _, PAGE, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
    if page.is_null() {
      return None;
    }
    ptr::copy_nonoverlapping(code.as_ptr(), page.cast::<u8>(), code.len());
    let mut before = 0;
    if VirtualProtect(page, PAGE, PAGE_EXECUTE_READ, &mut before) == 0 {
      return None;
    }
    FlushInstructionCache(GetCurrentProcess(), page, code.len());
    Some(page as usize)
  }
}
