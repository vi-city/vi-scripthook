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

pub(crate) struct Hook<T> {
  original: OnceLock<T>,
  enabled: AtomicBool,
}

impl<T: Copy> Hook<T> {
  pub(crate) const fn new() -> Self {
    Self {
      original: OnceLock::new(),
      enabled: AtomicBool::new(false),
    }
  }

  pub(crate) fn is_enabled(&self) -> bool {
    self.enabled.load(Ordering::Acquire)
  }

  pub(crate) fn original(&self) -> Option<T> {
    self.original.get().copied()
  }

  /// # Safety
  /// `target` is a hook made by MinHook and `original` is its typed trampoline.
  pub(crate) unsafe fn enable(&self, target: *mut c_void, original: T, name: &str) {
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

/// # Safety
/// Both functions have the same ABI and remain mapped while the hook is installed.
pub(crate) unsafe fn create(target: *mut c_void, detour: *mut c_void, name: &str) -> Option<*mut c_void> {
  // SAFETY: caller supplies a verified target and the detour with its exact ABI.
  unsafe { MinHook::create_hook(target, detour) }
    .inspect_err(|error| tracing::warn!(name, ?error, "could not create native text hook"))
    .ok()
}

static GAMER: Hook<Writer> = Hook::new();
static NETWORK_RECORD: Hook<Writer> = Hook::new();

pub(crate) fn available(output: ManagedOutput) -> bool {
  let hook = match output {
    ManagedOutput::GamerDetails => &GAMER,
    ManagedOutput::NetworkRecordDetails => &NETWORK_RECORD,
    _ => return false,
  };
  hook.is_enabled()
}

pub(crate) fn install(base: usize, image: &ImageView<'_>) {
  install_writer(
    &GAMER,
    base,
    vm::gamer_display_name_writer(image),
    gamer,
    "gamer display name",
  );
  install_writer(
    &NETWORK_RECORD,
    base,
    vm::network_record_text_writer(image),
    network_record,
    "network record",
  );
}

fn install_writer(hook: &Hook<Writer>, base: usize, rva: Option<u32>, detour: Writer, name: &str) {
  let Some(rva) = rva else {
    tracing::warn!(name, "native text writer is unavailable on this image");
    return;
  };
  let target = (base + rva as usize) as *mut c_void;
  // SAFETY: the caller supplies a verified text writer's RVA and a detour with its exact ABI.
  if let Some(trampoline) = unsafe { create(target, detour as *mut c_void, name) } {
    // SAFETY: MinHook returned the original writer's callable trampoline.
    let original = unsafe { mem::transmute::<*mut c_void, Writer>(trampoline) };
    // SAFETY: the target and trampoline refer to the just-created hook.
    unsafe { hook.enable(target, original, name) };
  }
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
unsafe fn forward(hook: &Hook<Writer>, destination: *mut u64, source: *const c_char) -> u8 {
  let Some(original) = hook.original() else { return 0 };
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
