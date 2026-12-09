//! `unsafe`: the game's GC inspects thread-local state while a native is active.

#![allow(unsafe_code)]

use std::{arch::asm, cell::Cell, mem, ptr, sync::OnceLock};

use vi_core::{
  pe::ImageView,
  places::{PROGRAM_VTABLE, PlaceError},
  vm::{self, TlsRead},
};
use vi_natives::signature::ManagedOutput;
use vi_process::memory;

thread_local! {
  static IN_TICK: Cell<bool> = const { Cell::new(false) };
}

type FindType = unsafe extern "win64" fn(*const u8, u64) -> *const u8;

struct ManagedArrayTypes {
  /// The tables of functions of a script thread of the game's pool and of a program, by address.
  thread_vtable: usize,
  program_vtable: usize,
  find_type: FindType,
}

static MANAGED_ARRAY_TYPES: OnceLock<ManagedArrayTypes> = OnceLock::new();

/// The image's base, and the RVA of the dispatcher's read of the TLS array.
static TLS_READ: OnceLock<(usize, u32)> = OnceLock::new();

/// How far the array of TLS blocks the game's code reads is from the TEB's own: nothing as the executable file
/// reads it, and what the loader's function adds where a loader has put one in the read's place. `None` where
/// the read is neither. It is looked at when the scope is first entered, in a tick: a loader changes the read
/// after it has mapped the image, which need not be before the scripthook starts.
static TLS_ARRAY_OFFSET: OnceLock<Option<usize>> = OnceLock::new();

fn tls_array_offset() -> Option<usize> {
  let &(base, rva) = TLS_READ.get()?;
  let mut read = [0; TlsRead::LEN];
  if !memory::read(base + rva as usize, &mut read) {
    return None;
  }
  match TlsRead::at(&read, rva)? {
    TlsRead::Teb => Some(0),
    TlsRead::Call { target } => {
      let function = base.checked_add_signed(isize::try_from(target).ok()?)?;
      let mut code = [0; vm::TLS_FUNCTION_LEN];
      memory::read(function, &mut code)
        .then(|| vm::tls_array_offset(&code))
        .flatten()
    }
  }
}

pub(crate) fn register(base: usize, image: &ImageView<'_>) {
  let read = match vm::native_stack_roots(image) {
    Ok(read) => read,
    Err(error) => {
      tracing::warn!(%error, "managed native outputs are unavailable on this image");
      return;
    }
  };
  if TLS_READ.set((base, read)).is_err() {
    tracing::warn!("the managed native output scope is already registered");
    return;
  }
  ManagedArrayTypes::register(base, image);
  // SAFETY: the verified VM can scan the native stack. The callback runs only inside the tick, which the
  // scripthook's own script thread calls as a command, with an active GC read gate, and the native depth stays
  // positive for the whole callback.
  if let Err(error) = unsafe { vi_natives::set_managed_output_scope(run) } {
    tracing::warn!(%error, "managed native output scope registration rejected");
  }
}

pub(crate) fn during_tick(tick: impl FnOnce()) {
  struct Tick(bool);

  impl Drop for Tick {
    fn drop(&mut self) {
      IN_TICK.set(self.0);
    }
  }

  let _tick = Tick(IN_TICK.replace(true));
  tick();
}

fn run(output: ManagedOutput, call: &mut dyn FnMut()) {
  if !IN_TICK.get() {
    return;
  }
  // SAFETY: `register` checked this build and the tick is executing on a script thread of the VM.
  let Some(_depth) = (unsafe { NativeDepth::enter(output) }) else {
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
  /// The caller is in the tick on a script thread of the game, whose TLS accesses have been verified.
  unsafe fn enter(output: ManagedOutput) -> Option<Self> {
    // Build 1.0.2.1, dispatcher 0x143DE22E3 and GC read gate 0x140671607.
    const ACTIVE_VM: usize = 0x1470;
    const VM_ID: usize = 0x3988;
    const READ_DEPTH: usize = 0x1460;
    const NATIVE_DEPTH: usize = 0x1270;
    let offset = (*TLS_ARRAY_OFFSET.get_or_init(|| {
      let offset = tls_array_offset();
      match offset {
        Some(offset) => tracing::info!(offset, "the game's TLS array is at this offset of the thread's own"),
        None => tracing::warn!("managed native outputs are unavailable: the game's TLS array is not found"),
      }
      offset
    }))?;
    let teb_slots: *const *mut u8;
    // SAFETY: this is the TEB access used by those routines on Windows x64.
    unsafe {
      asm!("mov {slots}, gs:[0x58]", slots = out(reg) teb_slots, options(nostack, readonly, preserves_flags));
    }
    if teb_slots.is_null() {
      return None;
    }
    // The game's code is given the array at this offset: `register` read it from what that code calls.
    let tls_slots = teb_slots.wrapping_byte_add(offset);
    // SAFETY: the interpreter on this thread initializes slot zero before it calls a command.
    let tls = unsafe { tls_slots.read() };
    if tls.is_null() {
      return None;
    }
    // SAFETY: the verified game TLS has an optional pointer to the current VM's state.
    let vm = unsafe { tls.add(ACTIVE_VM).cast::<*const u8>().read() };
    if vm.is_null() {
      return None;
    }
    // SAFETY: the VM state is live on the current script thread. The counter arrays each have three entries.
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
    // SAFETY: the verified VM read gate is held on the script thread the tick is on.
    if !unsafe { current_script_supports(tls, output) } {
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
/// `tls` is the game TLS of the script thread the tick is on.
unsafe fn current_script_supports(tls: *const u8, output: ManagedOutput) -> bool {
  // SAFETY: build 1.0.2.1 lookup 0x144F61F00 reads the current script through this TLS field.
  let script = unsafe { tls.add(0x1478).cast::<*const u8>().read() };
  if script.is_null() {
    return false;
  }
  // SAFETY: the current context holds its live script thread at +8.
  let thread = unsafe { script.add(8).cast::<*const u8>().read() };
  if thread.is_null() {
    return false;
  }
  // SAFETY: 0x144F61F00 gets the current thread's registry ID at +0x348.
  if unsafe { thread.add(0x348).cast::<u32>().read() } == 0 {
    return false;
  }
  match output {
    ManagedOutput::FactionTrace => true,
    // SAFETY: this is the live script thread the tick is on, with its VM read gate held.
    ManagedOutput::CombatContext | ManagedOutput::VariantRegistry | ManagedOutput::OutfitCounts => MANAGED_ARRAY_TYPES
      .get()
      .is_some_and(|types| unsafe { types.available(thread, output) }),
  }
}

impl ManagedArrayTypes {
  fn register(base: usize, image: &ImageView<'_>) {
    let at = |rva: u32| base + rva as usize;
    let found = || -> Result<Self, PlaceError> {
      Ok(Self {
        thread_vtable: at(vm::thread_vtable(image)?),
        program_vtable: at(PROGRAM_VTABLE.find(image)?),
        // SAFETY: the image has this routine where its code was found, and stays mapped throughout runtime.
        find_type: unsafe { mem::transmute::<usize, FindType>(at(vm::script_type_lookup(image)?)) },
      })
    };
    match found() {
      Ok(types) => {
        if MANAGED_ARRAY_TYPES.set(types).is_err() {
          tracing::warn!("script type lookup is already registered");
        }
      }
      Err(error) => tracing::warn!(%error, "managed arrays are unavailable on this image"),
    }
  }

  /// # Safety
  /// The thread is the registered active script on this OS thread, with the VM read gate held.
  unsafe fn available(&self, thread: *const u8, output: ManagedOutput) -> bool {
    let (element_hash, element_bytes) = match output {
      ManagedOutput::CombatContext | ManagedOutput::VariantRegistry => (0xFB9E_D3D4_10ED_B0D9, 4u16),
      ManagedOutput::OutfitCounts => (0xACDB_F465_B568_F414, 8u16),
      ManagedOutput::FactionTrace => return false,
    };
    // SAFETY: build 1.0.2.1 script thread vtable 0x146308290 has the always-true predicate at +0x58.
    // 0x144F61E80 only supplies the thread ID for an eligible thread, and ignores state 7.
    let pool_thread = unsafe { thread.cast::<usize>().read() } == self.thread_vtable;
    if !pool_thread || unsafe { thread.add(0x344).read() } >= 4 {
      return false;
    }
    // SAFETY: serializer 0x142E88E50 reads its descriptor cache and the retained program from this thread.
    let (cached, program) = unsafe {
      (
        thread.add(0x268).cast::<*const u8>().read(),
        thread.add(0x270).cast::<*const u8>().read(),
      )
    };
    let descriptor = if output == ManagedOutput::CombatContext && !cached.is_null() {
      cached
    } else {
      // SAFETY: the active thread retains the linked program. This vtable's import accessor is read-only.
      if program.is_null() || unsafe { program.cast::<usize>().read() } != self.program_vtable {
        return false;
      }
      // SAFETY: the program, its imports, and the code and ABI of the read-only lookup have been verified.
      unsafe { (self.find_type)(program, element_hash) }
    };
    if descriptor.is_null() {
      return false;
    }
    // SAFETY: a cached or resolved descriptor remains live with the active program.
    unsafe {
      descriptor.add(0x10).cast::<u64>().read() == element_hash
        && descriptor.add(0x70).cast::<u16>().read() == element_bytes
        && descriptor.add(8).cast::<u64>().read() == (u64::from(element_bytes) << 3 | 1)
    }
  }
}

impl Drop for NativeDepth {
  fn drop(&mut self) {
    // SAFETY: the guard runs on the same thread and restores the counter it advanced on entry.
    unsafe { self.counter.write(self.previous) };
  }
}
