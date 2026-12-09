//! `unsafe`: forwards a verified game function and copies its C string while the source is live.

#![allow(unsafe_code)]

use std::{
  ffi::{CStr, c_char, c_void},
  mem, panic,
  sync::{
    OnceLock,
    atomic::{AtomicBool, Ordering},
  },
};

use minhook::MinHook;
use vi_core::{pe::ImageView, vm};

type Writer = unsafe extern "win64" fn(*mut u64, *const c_char) -> u8;

static ORIGINAL: OnceLock<Writer> = OnceLock::new();
static ENABLED: AtomicBool = AtomicBool::new(false);

pub(crate) fn available() -> bool {
  ENABLED.load(Ordering::Acquire)
}

pub(crate) fn install(base: usize, image: &ImageView<'_>) {
  let Some(rva) = vm::gamer_display_name_writer(image) else {
    tracing::warn!("gamer display names are unavailable on this image");
    return;
  };
  let target = (base + rva as usize) as *mut c_void;
  // SAFETY: the checked code is the text writer and the detour has its exact ABI.
  let trampoline = match unsafe { MinHook::create_hook(target, on_write as Writer as *mut c_void) } {
    Ok(trampoline) => trampoline,
    Err(error) => {
      tracing::warn!(?error, "could not create the gamer display name hook");
      return;
    }
  };
  // SAFETY: MinHook returned the original writer's callable trampoline.
  let original = unsafe { mem::transmute::<*mut c_void, Writer>(trampoline) };
  enable(target, original);
}

fn enable(target: *mut c_void, original: Writer) {
  if ORIGINAL.set(original).is_err() {
    tracing::warn!("gamer display name hook is already registered");
    return;
  }
  // SAFETY: the matching trampoline has been published before enabling the detour.
  if let Err(error) = unsafe { MinHook::enable_hook(target) } {
    tracing::warn!(?error, "could not enable the gamer display name hook");
    return;
  }
  ENABLED.store(true, Ordering::Release);
}

unsafe extern "win64" fn on_write(destination: *mut u64, source: *const c_char) -> u8 {
  let Some(original) = ORIGINAL.get() else { return 0 };
  if !source.is_null()
    && panic::catch_unwind(|| {
      vi_natives::capture_gamer_name(destination as u64, || {
        // SAFETY: the worker owns the terminated source string through this call, before cleanup.
        unsafe { CStr::from_ptr(source) }.to_string_lossy().into_owned()
      });
    })
    .is_err()
  {
    tracing::error!("capturing the gamer display name panicked");
  }
  // SAFETY: the caller's arguments are forwarded untouched to the original writer.
  unsafe { original(destination, source) }
}
