//! `unsafe`: `DllMain` and the `.drectve` section are link-level items.

#![allow(unsafe_code)]

use std::{ffi::c_void, thread};

use windows_sys::Win32::{Foundation::HMODULE, System::SystemServices::DLL_PROCESS_ATTACH};

// The export forwarders to the system DLL, as linker directives (`build.rs`).
include!(concat!(env!("OUT_DIR"), "/forwarders.rs"));

#[unsafe(no_mangle)]
extern "system" fn DllMain(module: HMODULE, reason: u32, _reserved: *mut c_void) -> i32 {
  if reason == DLL_PROCESS_ATTACH {
    // Loading a DLL from here would run under the loader lock. The thread starts once the lock is free.
    let module = module as usize;
    thread::spawn(move || crate::load_scripthook(module));
  }
  1
}
