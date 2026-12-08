//! The DLL's entry point.
//!
//! `unsafe` because `DllMain` is an unmangled, link-level name that Windows calls.

#![allow(unsafe_code)]

use std::{ffi::c_void, thread};

use windows_sys::Win32::{Foundation::HMODULE, System::SystemServices::DLL_PROCESS_ATTACH};

#[unsafe(no_mangle)]
extern "system" fn DllMain(module: HMODULE, reason: u32, _reserved: *mut c_void) -> i32 {
  if reason == DLL_PROCESS_ATTACH {
    // Nothing of the scripthook may run under the loader lock, which DllMain holds. The thread starts once it is
    // free.
    let module = module as usize;
    thread::spawn(move || crate::start(module));
  }
  1
}
