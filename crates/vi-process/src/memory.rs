//! `unsafe`: `VirtualQuery` and `ReadProcessMemory` through FFI, and `bytes` hands out memory no Rust code owns.

#![allow(unsafe_code)]

use std::{mem, ops::Range, slice};

use windows_sys::Win32::System::{
  Diagnostics::Debug::ReadProcessMemory,
  Memory::{
    MEM_COMMIT, MEM_FREE, MEM_IMAGE, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE,
    PAGE_EXECUTE_WRITECOPY, PAGE_GUARD, PAGE_READONLY, PAGE_READWRITE, PAGE_WRITECOPY, VirtualQuery,
  },
  SystemInformation::{GetSystemInfo, SYSTEM_INFO},
  Threading::GetCurrentProcess,
};

pub const PAGE: usize = 0x1000;

pub struct Region {
  base: usize,
  allocation_base: usize,
  size: usize,
  state: u32,
  protect: u32,
  kind: u32,
}

impl Region {
  pub fn at(address: usize) -> Option<Region> {
    // SAFETY: all-zero is a valid MEMORY_BASIC_INFORMATION, and VirtualQuery writes at most the size it is given.
    let info = unsafe {
      let mut info: MEMORY_BASIC_INFORMATION = mem::zeroed();
      let written = VirtualQuery(address as *const _, &mut info, mem::size_of_val(&info));
      (written != 0).then_some(info)?
    };
    Some(Region {
      base: info.BaseAddress as usize,
      allocation_base: info.AllocationBase as usize,
      size: info.RegionSize,
      state: info.State,
      protect: info.Protect,
      kind: info.Type,
    })
  }

  pub fn base(&self) -> usize {
    self.base
  }

  pub fn allocation_base(&self) -> usize {
    self.allocation_base
  }

  pub fn end(&self) -> usize {
    self.base.saturating_add(self.size)
  }

  pub fn is_readable(&self) -> bool {
    const READABLE: u32 = PAGE_READONLY
      | PAGE_READWRITE
      | PAGE_WRITECOPY
      | PAGE_EXECUTE_READ
      | PAGE_EXECUTE_READWRITE
      | PAGE_EXECUTE_WRITECOPY;
    self.state == MEM_COMMIT && self.protect & READABLE != 0 && self.protect & PAGE_GUARD == 0
  }

  pub fn is_image(&self) -> bool {
    self.kind == MEM_IMAGE
  }

  pub fn is_free(&self) -> bool {
    self.state == MEM_FREE
  }
}

pub fn is_readable(start: usize, len: usize) -> bool {
  let Some(end) = start.checked_add(len) else {
    return false;
  };
  let mut address = start;
  while address < end {
    match Region::at(address) {
      Some(region) if region.is_readable() && region.end() > address => address = region.end(),
      _ => return false,
    }
  }
  true
}

/// # Safety
///
/// The memory must stay mapped and unchanged for as long as the slice is used: the read-only part of an image that is
/// never unloaded, for instance.
pub unsafe fn bytes(address: usize, len: usize) -> Option<&'static [u8]> {
  // SAFETY: the range is committed and readable now, and the caller vouches that it stays so, unchanged.
  is_readable(address, len).then(|| unsafe { slice::from_raw_parts(address as *const u8, len) })
}

/// Copies what is at `address` into `into`. `false` when any of it cannot be read: this is how memory that may be
/// gone the next moment is looked at, since Windows fails the copy where a read of one's own would fault.
pub fn read(address: usize, into: &mut [u8]) -> bool {
  let mut copied = 0;
  // SAFETY: the process is this one and the destination is `into`'s own bytes, of the length given. A source that
  // is not readable makes the call fail, not fault.
  let done = unsafe {
    ReadProcessMemory(
      GetCurrentProcess(),
      address as *const _,
      into.as_mut_ptr().cast(),
      into.len(),
      &mut copied,
    )
  };
  done != 0 && copied == into.len()
}

pub fn address_space() -> Range<usize> {
  // SAFETY: all-zero is a valid SYSTEM_INFO, and GetSystemInfo fills it.
  let info = unsafe {
    let mut info: SYSTEM_INFO = mem::zeroed();
    GetSystemInfo(&mut info);
    info
  };
  info.lpMinimumApplicationAddress as usize..info.lpMaximumApplicationAddress as usize
}
