//! `cargo xtask selftest`: runs the loader and the scripthook in this
//! process, against the game image, without starting the game.
//!
//! The DLLs are installed into a stand-in for larp's folder. The game
//! executable is mapped the way larp's copy of it is mapped in `larp.exe`: by
//! the Windows loader, at a base Windows picks. Then the proxy is loaded, and
//! the test checks that
//!
//! - every export of the system DLL resolves through the proxy to the system
//!   DLL's own function, and
//! - the scripthook finds the image and the same handlers as a scan of the
//!   file.

use std::ffi::c_void;
use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr;
use std::thread;
use std::time::{Duration, Instant};

use vi_core::natives;
use vi_core::pe::ImageView;
use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::System::LibraryLoader::{
    DONT_RESOLVE_DLL_REFERENCES, GetProcAddress, LoadLibraryExW,
};

use crate::install;
use crate::{Options, workspace_root};

const LOG_TIMEOUT: Duration = Duration::from_secs(30);

pub fn run(options: &Options<'_>) -> Result<(), String> {
    let exe = options.path("--exe", "game_scarlett_master.exe");
    let proxy = install::proxy(options)?;

    let built = install::build(proxy)?;
    let stage = workspace_root().join("target").join("selftest");
    if stage.exists() {
        fs::remove_dir_all(&stage).map_err(|error| format!("{}: {error}", stage.display()))?;
    }
    let installed = install::install(&built, &stage, proxy)?;

    let expected = {
        let data = fs::read(&exe).map_err(|error| format!("{}: {error}", exe.display()))?;
        let image =
            ImageView::from_file(&data).map_err(|error| format!("{}: {error}", exe.display()))?;
        natives::scan(&image).map_err(|error| error.to_string())?
    };

    // Imports stay unresolved and no code of the image runs.
    let game = load(&exe, DONT_RESOLVE_DLL_REFERENCES)?;
    println!("game image mapped at {:#X}", game as usize);

    let loader = load(&installed.loader, 0)?;
    check_forwarders(loader, proxy)?;

    let log_path = installed.scripthook.with_file_name("vi_scripthook.log");
    let log = wait_for_log(&log_path)?;
    println!("--- {}", log_path.display());
    print!("{log}");
    println!("---");

    let wanted = [
        format!("base={:#X}", game as usize),
        format!("handlers={}", expected.entries.len()),
        format!("fingerprint={:016X}", expected.fingerprint()),
    ];
    match wanted.iter().find(|text| !log.contains(text.as_str())) {
        Some(missing) => Err(format!("the scripthook's log does not say \"{missing}\"")),
        None => {
            println!(
                "selftest passed: the scripthook found the image and the handlers a scan of the file finds"
            );
            Ok(())
        }
    }
}

fn check_forwarders(loader: *mut c_void, proxy: &str) -> Result<(), String> {
    let system_root =
        std::env::var("SystemRoot").map_err(|_| "SystemRoot is not set".to_owned())?;
    let system_path = PathBuf::from(system_root)
        .join("System32")
        .join(format!("{proxy}.dll"));
    let system = load(&system_path, 0)?;
    let data =
        fs::read(&system_path).map_err(|error| format!("{}: {error}", system_path.display()))?;
    let image = ImageView::from_file(&data)
        .map_err(|error| format!("{}: {error}", system_path.display()))?;

    let exports = image.exports();
    let mut checked = 0;
    for export in &exports {
        if export.name == Some("DllMain") {
            continue;
        }
        let name = export.name.map(|name| format!("{name}\0"));
        // A name, or an ordinal in the low word of the pointer.
        let key = name
            .as_ref()
            .map_or(export.ordinal as usize as *const u8, |name| name.as_ptr());
        // SAFETY: both modules are loaded, and `key` is a NUL-terminated name
        // that outlives the calls or an ordinal.
        let (ours, theirs) = unsafe { (GetProcAddress(loader, key), GetProcAddress(system, key)) };
        if ours.is_none() || ours.map(|f| f as usize) != theirs.map(|f| f as usize) {
            let label = export
                .name
                .map_or_else(|| format!("#{}", export.ordinal), str::to_owned);
            return Err(format!(
                "{proxy}.dll export {label} does not reach the system DLL through the proxy"
            ));
        }
        checked += 1;
    }
    println!("{checked} exports of {proxy}.dll reach the system DLL through the proxy");
    Ok(())
}

fn load(path: &Path, flags: u32) -> Result<*mut c_void, String> {
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: `wide` is a NUL-terminated path that outlives the call.
    let module = unsafe { LoadLibraryExW(wide.as_ptr(), ptr::null_mut(), flags) };
    if module.is_null() {
        // SAFETY: reads the calling thread's last error code.
        Err(format!(
            "could not load {}: Windows error {}",
            path.display(),
            unsafe { GetLastError() }
        ))
    } else {
        Ok(module)
    }
}

/// The scripthook's log, once it holds the result of the native scan.
fn wait_for_log(path: &Path) -> Result<String, String> {
    let deadline = Instant::now() + LOG_TIMEOUT;
    loop {
        let log = fs::read_to_string(path).unwrap_or_default();
        const FINAL_EVENTS: [&str; 4] = [
            "natives scanned",
            "native scan failed",
            "no game image",
            "panic",
        ];
        if FINAL_EVENTS.iter().any(|event| log.contains(event)) {
            return Ok(log);
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "{}: no scan result after {} s. The log so far:\n{log}",
                path.display(),
                LOG_TIMEOUT.as_secs()
            ));
        }
        thread::sleep(Duration::from_millis(50));
    }
}
