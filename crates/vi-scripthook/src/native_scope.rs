//! `unsafe`: the game's GC inspects thread-local state while a native is active.

#![allow(unsafe_code)]

use std::{arch::asm, cell::Cell, ptr};

use vi_core::{pe::ImageView, vm};

thread_local! {
  static IN_DISPATCH_TICK: Cell<bool> = const { Cell::new(false) };
}

pub(crate) fn register(image: &ImageView<'_>) {
  if !vm::supports_native_stack_roots(image) {
    tracing::warn!("managed native outputs are unavailable on this image");
    return;
  }
  // SAFETY: the verified VM can scan the native stack. The callback runs only inside a dispatch tick with an
  // active GC read gate, and the native depth stays positive for the whole callback.
  if let Err(error) = unsafe { vi_natives::set_managed_output_scope(run) } {
    tracing::warn!(%error, "managed native output scope registration rejected");
  }
}

pub(crate) fn during_dispatch_tick(tick: impl FnOnce()) {
  struct DispatchTick(bool);

  impl Drop for DispatchTick {
    fn drop(&mut self) {
      IN_DISPATCH_TICK.set(self.0);
    }
  }

  let _tick = DispatchTick(IN_DISPATCH_TICK.replace(true));
  tick();
}

fn run(call: &mut dyn FnMut()) {
  if !IN_DISPATCH_TICK.get() {
    return;
  }
  // SAFETY: `register` checked this build and the dispatch detour is executing on the VM's thread.
  let Some(_depth) = (unsafe { NativeDepth::enter() }) else {
    return;
  };
  call();
}

struct NativeDepth {
  counter: *mut i32,
  previous: i32,
}

impl NativeDepth {
  /// # Safety
  /// The caller is in a dispatch tick on a game thread whose TLS accesses have been verified.
  unsafe fn enter() -> Option<Self> {
    // Build 1.0.2.1, dispatcher 0x143DE22E3 and GC read gate 0x140671607.
    const ACTIVE_VM: usize = 0x1470;
    const VM_ID: usize = 0x3988;
    const READ_DEPTH: usize = 0x1460;
    const NATIVE_DEPTH: usize = 0x1270;
    let tls_slots: *const *mut u8;
    // SAFETY: this is the TEB access used by those routines on Windows x64.
    unsafe {
      asm!("mov {slots}, gs:[0x58]", slots = out(reg) tls_slots, options(nostack, readonly, preserves_flags));
    }
    if tls_slots.is_null() {
      return None;
    }
    // SAFETY: the dispatch on this thread initializes slot zero before entering the handler.
    let tls = unsafe { tls_slots.read() };
    // SAFETY: the dispatcher is on the verified thread, with its initialized game TLS.
    if tls.is_null() || !unsafe { has_current_script(tls) } {
      return None;
    }
    // SAFETY: the verified game TLS has an optional pointer to the current VM's state.
    let vm = unsafe { tls.add(ACTIVE_VM).cast::<*const u8>().read() };
    if vm.is_null() {
      return None;
    }
    // SAFETY: the VM state is live on the current dispatch thread. The counter arrays each have three entries.
    let id = unsafe { vm.add(VM_ID).cast::<u32>().read() };
    if id >= 3 {
      return None;
    }
    let offset = id as usize * size_of::<i32>();
    // SAFETY: these are aligned per-VM counters in the current thread's TLS.
    let (reading, counter) = unsafe {
      (
        tls.add(READ_DEPTH + offset).cast::<i32>().read(),
        tls.add(NATIVE_DEPTH + offset).cast::<i32>(),
      )
    };
    if reading <= 0 {
      return None;
    }
    // SAFETY: the TLS counter is owned by this thread and its address remains valid through the callback.
    let previous = unsafe { counter.read() };
    if !(0..i32::MAX).contains(&previous) {
      return None;
    }
    // SAFETY: the VM uses the same counter to decide whether to capture this native stack before GC.
    unsafe { ptr::write(counter, previous + 1) };
    Some(Self { counter, previous })
  }
}

/// # Safety
/// `tls` is the game TLS of the active dispatch thread.
unsafe fn has_current_script(tls: *const u8) -> bool {
  // SAFETY: build 1.0.2.1 lookup 0x144F61F00 reads the current script through this TLS field.
  let script = unsafe { tls.add(0x1478).cast::<*const u8>().read() };
  if script.is_null() {
    return false;
  }
  // SAFETY: the current script lives on the dispatch thread and holds its registered program at +8.
  let program = unsafe { script.add(8).cast::<*const u8>().read() };
  if program.is_null() {
    return false;
  }
  // SAFETY: the current program stays live while the script executes. The registry ID is at +0x348.
  unsafe { program.add(0x348).cast::<u32>().read() != 0 }
}

impl Drop for NativeDepth {
  fn drop(&mut self) {
    // SAFETY: the guard runs on the same thread and restores the counter it advanced on entry.
    unsafe { self.counter.write(self.previous) };
  }
}
