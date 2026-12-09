//! `unsafe`: forwards verified VM text writers and copies their C strings while the sources are live.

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
use vi_natives::signature::ManagedOutput;

type Writer = unsafe extern "win64" fn(*mut u64, *const c_char) -> u8;

struct Hook {
  original: OnceLock<Writer>,
  enabled: AtomicBool,
}

impl Hook {
  const fn new() -> Self {
    Self {
      original: OnceLock::new(),
      enabled: AtomicBool::new(false),
    }
  }

  fn install(&self, base: usize, rva: Option<u32>, detour: Writer, name: &str) {
    let Some(rva) = rva else {
      tracing::warn!(name, "native text writer is unavailable on this image");
      return;
    };
    let target = (base + rva as usize) as *mut c_void;
    // SAFETY: the caller supplies a verified text writer's RVA and a detour with its exact ABI.
    let trampoline = match unsafe { MinHook::create_hook(target, detour as *mut c_void) } {
      Ok(trampoline) => trampoline,
      Err(error) => {
        tracing::warn!(name, ?error, "could not create native text hook");
        return;
      }
    };
    // SAFETY: MinHook returned the matched writer's callable trampoline.
    let original = unsafe { mem::transmute::<*mut c_void, Writer>(trampoline) };
    self.enable(target, original, name);
  }

  fn enable(&self, target: *mut c_void, original: Writer, name: &str) {
    if self.original.set(original).is_err() {
      tracing::warn!(name, "native text hook is already registered");
      return;
    }
    // SAFETY: the matching trampoline has been published before enabling the detour.
    if let Err(error) = unsafe { MinHook::enable_hook(target) } {
      tracing::warn!(name, ?error, "could not enable native text hook");
      return;
    }
    self.enabled.store(true, Ordering::Release);
  }
}

static GAMER: Hook = Hook::new();
static NETWORK_RECORD: Hook = Hook::new();

pub(crate) fn available(output: ManagedOutput) -> bool {
  let hook = match output {
    ManagedOutput::GamerDetails => &GAMER,
    ManagedOutput::NetworkRecordDetails => &NETWORK_RECORD,
    _ => return false,
  };
  hook.enabled.load(Ordering::Acquire)
}

pub(crate) fn install(base: usize, image: &ImageView<'_>) {
  GAMER.install(base, vm::gamer_display_name_writer(image), gamer, "gamer display name");
  NETWORK_RECORD.install(
    base,
    vm::network_record_text_writer(image),
    network_record,
    "network record",
  );
}

unsafe extern "win64" fn gamer(destination: *mut u64, source: *const c_char) -> u8 {
  // SAFETY: the caller passed the original gamer text writer's arguments.
  unsafe { forward(&GAMER, destination, source) }
}

unsafe extern "win64" fn network_record(destination: *mut u64, source: *const c_char) -> u8 {
  // SAFETY: the caller passed the original network record text writer's arguments.
  unsafe { forward(&NETWORK_RECORD, destination, source) }
}

/// # Safety
/// The arguments came from a call to the writer installed in `hook`.
unsafe fn forward(hook: &Hook, destination: *mut u64, source: *const c_char) -> u8 {
  let Some(original) = hook.original.get() else { return 0 };
  if panic::catch_unwind(|| {
    vi_natives::capture_native_text(destination as u64, || {
      if source.is_null() {
        // Both writers treat null as empty through 0x144F136C0.
        return String::new();
      }
      // SAFETY: the worker owns the terminated source string through this call, before cleanup.
      unsafe { CStr::from_ptr(source) }.to_string_lossy().into_owned()
    });
  })
  .is_err()
  {
    tracing::error!("capturing native text panicked");
  }
  // SAFETY: the caller's arguments are forwarded untouched to the original writer.
  unsafe { original(destination, source) }
}
