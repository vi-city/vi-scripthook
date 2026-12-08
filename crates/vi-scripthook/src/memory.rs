//! Questions about this process's own address space.

use std::mem;
use std::ops::Range;

use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_IMAGE, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE,
    PAGE_EXECUTE_WRITECOPY, PAGE_GUARD, PAGE_READONLY, PAGE_READWRITE, PAGE_WRITECOPY,
    VirtualQuery,
};
use windows_sys::Win32::System::SystemInformation::{GetSystemInfo, SYSTEM_INFO};

pub const PAGE: usize = 0x1000;

/// A run of pages with one state and protection.
pub struct Region {
    pub base: usize,
    /// Where the allocation this region belongs to starts: for a loaded
    /// image, its base address.
    pub allocation_base: usize,
    pub size: usize,
    state: u32,
    protect: u32,
    kind: u32,
}

impl Region {
    /// The region that holds `address`.
    pub fn at(address: usize) -> Option<Region> {
        // SAFETY: all-zero is a valid MEMORY_BASIC_INFORMATION, and
        // VirtualQuery writes at most the size it is given.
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
            Some(region) if region.is_readable() && region.end() > address => {
                address = region.end()
            }
            _ => return false,
        }
    }
    true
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
