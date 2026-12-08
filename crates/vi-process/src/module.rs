//! The modules loaded in this process. A module is named by its base address, which is also its Windows handle.
//!
//! `unsafe` because the Windows loader is reached through FFI.

#![allow(unsafe_code)]

use std::{
  ffi::{CStr, OsString},
  fmt,
  os::windows::ffi::{OsStrExt, OsStringExt},
  path::{Path, PathBuf},
  ptr,
};

use windows_sys::Win32::{
  Foundation::{GetLastError, HMODULE},
  System::LibraryLoader::{DONT_RESOLVE_DLL_REFERENCES, GetModuleFileNameW, GetProcAddress, LoadLibraryExW},
};

/// The file a module was loaded from. `0` is the process's program.
pub fn path(module: usize) -> Option<PathBuf> {
  let mut buffer = vec![0u16; 1024];
  // SAFETY: the buffer is writable for the length passed.
  let len = unsafe { GetModuleFileNameW(module as HMODULE, buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
  (len != 0 && len < buffer.len()).then(|| PathBuf::from(OsString::from_wide(&buffer[..len])))
}

#[derive(Debug, PartialEq, Eq)]
pub struct LoadError {
  path: PathBuf,
  /// The Windows error code.
  code: u32,
}

impl fmt::Display for LoadError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "could not load {}: Windows error {}", self.path.display(), self.code)
  }
}

impl std::error::Error for LoadError {}

/// Loads a DLL as a program would: its imports resolved and its entry point run.
pub fn load(path: &Path) -> Result<usize, LoadError> {
  load_with(path, 0)
}

/// Maps an image the way the loader lays one out, at a base Windows picks and relocated to it, but resolves none of
/// its imports and runs none of its code.
pub fn map_image(path: &Path) -> Result<usize, LoadError> {
  load_with(path, DONT_RESOLVE_DLL_REFERENCES)
}

fn load_with(path: &Path, flags: u32) -> Result<usize, LoadError> {
  let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
  // SAFETY: `wide` is a NUL-terminated path that outlives the call.
  let module = unsafe { LoadLibraryExW(wide.as_ptr(), ptr::null_mut(), flags) };
  if module.is_null() {
    // SAFETY: reads the calling thread's last error code.
    Err(LoadError {
      path: path.to_owned(),
      code: unsafe { GetLastError() },
    })
  } else {
    Ok(module as usize)
  }
}

/// The address `module` exports under `name`, forwarders followed.
pub fn export_by_name(module: usize, name: &CStr) -> Option<usize> {
  // SAFETY: `name` is NUL-terminated and outlives the call; a wrong handle only makes the lookup fail.
  unsafe { GetProcAddress(module as HMODULE, name.as_ptr().cast()) }.map(|function| function as usize)
}

/// The address `module` exports under `ordinal`, forwarders followed.
pub fn export_by_ordinal(module: usize, ordinal: u16) -> Option<usize> {
  // SAFETY: a pointer whose value fits 16 bits is how GetProcAddress takes an ordinal; it is never read.
  unsafe { GetProcAddress(module as HMODULE, usize::from(ordinal) as *const u8) }.map(|function| function as usize)
}
