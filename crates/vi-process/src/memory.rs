//! Questions about this process's own address space.
//!
//! `unsafe` because Windows answers them through FFI, and because [`bytes`] hands out memory no Rust code owns.

#![allow(unsafe_code)]

use std::{mem, ops::Range, slice};

use windows_sys::Win32::System::{
  Memory::{
    MEM_COMMIT, MEM_IMAGE, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY,
    PAGE_GUARD, PAGE_READONLY, PAGE_READWRITE, PAGE_WRITECOPY, VirtualQuery,
  },
  SystemInformation::{GetSystemInfo, SYSTEM_INFO},
};

pub const PAGE: usize = 0x1000;

/// A run of pages with one state and protection.
pub struct Region {
  base: usize,
  allocation_base: usize,
  size: usize,
  state: u32,
  protect: u32,
  kind: u32,
}

impl Region {
  /// The region that holds `address`.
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

  /// Where the allocation this region belongs to starts: for a loaded image, its base address.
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

  /// Whether the region is part of a module mapped by the Windows loader.
  pub fn is_image(&self) -> bool {
    self.kind == MEM_IMAGE
  }
}

/// Whether every byte of `start..start + len` can be read right now.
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

/// `len` bytes at `address`, if they can be read right now.
///
/// # Safety
///
/// The memory must stay mapped and unchanged for as long as the slice is used: the read-only part of an image that is
/// never unloaded, for instance.
pub unsafe fn bytes(address: usize, len: usize) -> Option<&'static [u8]> {
  // SAFETY: the range is committed and readable now, and the caller vouches that it stays so, unchanged.
  is_readable(address, len).then(|| unsafe { slice::from_raw_parts(address as *const u8, len) })
}

/// The addresses user-mode memory can have.
pub fn address_space() -> Range<usize> {
  // SAFETY: all-zero is a valid SYSTEM_INFO, and GetSystemInfo fills it.
  let info = unsafe {
    let mut info: SYSTEM_INFO = mem::zeroed();
    GetSystemInfo(&mut info);
    info
  };
  info.lpMinimumApplicationAddress as usize..info.lpMaximumApplicationAddress as usize
}
