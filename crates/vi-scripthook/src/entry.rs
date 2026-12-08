//! `unsafe`: `DllMain` is a link-level name that Windows calls.

#![allow(unsafe_code)]

use std::{ffi::c_void, thread};

use windows_sys::Win32::{Foundation::HMODULE, System::SystemServices::DLL_PROCESS_ATTACH};

#[unsafe(no_mangle)]
extern "system" fn DllMain(module: HMODULE, reason: u32, _reserved: *mut c_void) -> i32 {
  if reason == DLL_PROCESS_ATTACH {
    // DllMain holds the loader lock. The thread starts once it is free.
    let module = module as usize;
    thread::spawn(move || crate::start(module));
  }
  1
}
