//! The way into the process.
//!
//! `larp.exe` imports a few system DLLs that Windows looks for beside the
//! program first. Built under one of their names and put in `Larp\bin`, this
//! DLL forwards every call to the system's copy (see `build.rs`) and loads the
//! scripthook. It does nothing else, so it rarely needs to change.

#![cfg(windows)]

use std::ffi::{OsString, c_void};
use std::fs;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::thread;

use windows_sys::Win32::Foundation::{GetLastError, HMODULE};
use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW, LoadLibraryW};
use windows_sys::Win32::System::SystemServices::DLL_PROCESS_ATTACH;

// The export forwarders to the system DLL, as linker directives.
include!(concat!(env!("OUT_DIR"), "/forwarders.rs"));

const SCRIPTHOOK: &str = "vi_scripthook.dll";
const LOG: &str = "vi_loader.log";

#[unsafe(no_mangle)]
extern "system" fn DllMain(module: HMODULE, reason: u32, _reserved: *mut c_void) -> i32 {
    if reason == DLL_PROCESS_ATTACH {
        // Loading a DLL from here would run under the loader lock. The thread
        // starts once the lock is free.
        let module = module as usize;
        thread::spawn(move || load_scripthook(module));
    }
    1
}

fn load_scripthook(module: usize) {
    let Some(own_dir) = module_path(module).and_then(|path| path.parent().map(Path::to_owned))
    else {
        return;
    };
    // `Larp\bin\<proxy>.dll` loads `Larp\mods\vi_scripthook.dll`; a copy
    // beside the proxy is the fallback.
    let candidates = [
        own_dir.join("..").join("mods").join(SCRIPTHOOK),
        own_dir.join(SCRIPTHOOK),
    ];
    let Some(scripthook) = candidates.iter().find(|path| path.exists()) else {
        report(
            &own_dir,
            &format!(
                "no {SCRIPTHOOK} in ..\\mods or beside the loader: only passing calls through"
            ),
        );
        return;
    };

    let wide: Vec<u16> = scripthook.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: `wide` is a NUL-terminated path that outlives the call.
    let loaded = unsafe { LoadLibraryW(wide.as_ptr()) };
    let outcome = if loaded.is_null() {
        // SAFETY: reads the calling thread's last error code.
        format!(
            "could not load {}: Windows error {}",
            scripthook.display(),
            unsafe { GetLastError() }
        )
    } else {
        format!("loaded {}", scripthook.display())
    };
    report(scripthook.parent().unwrap_or(&own_dir), &outcome);
}

/// One line saying what the loader did, replacing the last run's.
fn report(dir: &Path, line: &str) {
    let _ = fs::write(dir.join(LOG), format!("{line}\r\n"));
}

fn module_path(module: usize) -> Option<PathBuf> {
    let mut buffer = vec![0u16; 1024];
    // SAFETY: the buffer is writable for the length passed.
    let len =
        unsafe { GetModuleFileNameW(module as HMODULE, buffer.as_mut_ptr(), buffer.len() as u32) }
            as usize;
    (len != 0 && len < buffer.len()).then(|| PathBuf::from(OsString::from_wide(&buffer[..len])))
}
