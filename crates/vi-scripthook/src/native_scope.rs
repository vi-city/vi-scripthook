//! `unsafe`: the game's GC inspects thread-local state while a native is active.

#![allow(unsafe_code)]

use std::{arch::asm, cell::Cell, mem, ptr, sync::OnceLock};

use vi_core::{
  pe::ImageView,
  places::{PROGRAM_VTABLE, PlaceError},
  vm::{self, TlsRead},
};
use vi_natives::{AnimationData, GpsDestination, signature::ManagedOutput};
use vi_process::memory;

thread_local! {
  static IN_TICK: Cell<bool> = const { Cell::new(false) };
}

type FindType = unsafe extern "win64" fn(*const u8, u64) -> *const u8;

struct ScriptTypes {
  /// The tables of functions of a script thread of the game's pool and of a program, by address.
  thread_vtable: usize,
  program_vtable: usize,
  find_type: FindType,
}

static SCRIPT_TYPES: OnceLock<ScriptTypes> = OnceLock::new();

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
  ScriptTypes::register(base, image);
  crate::managed_text::install(base, image);
  crate::network_group_text::install(base, image);
  // SAFETY: the verified VM can scan the native stack. The callback runs only inside the tick, which the
  // scripthook's own script thread calls as a command, with an active GC read gate, and the native depth stays
  // positive for the whole callback.
  if let Err(error) = unsafe { vi_natives::set_managed_output_scope(run) } {
    tracing::warn!(%error, "managed native output scope registration rejected");
  }
  register_animation_data(image);
}

fn register_animation_data(image: &ImageView<'_>) {
  if SCRIPT_TYPES.get().is_none() || vm::animation_data_allocator(image).is_none() {
    tracing::warn!("AnimationData is unavailable on this image");
    return;
  }
  // SAFETY: the allocator and stack root support have been verified. The callback validates the active type.
  if let Err(error) = unsafe { vi_natives::set_animation_data_host(animation_data) } {
    tracing::warn!(%error, "AnimationData host registration rejected");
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

pub(crate) fn in_tick() -> bool {
  IN_TICK.get()
}

fn run(output: ManagedOutput, call: &mut dyn FnMut()) {
  if !IN_TICK.get() {
    return;
  }
  // SAFETY: `register` checked this build and the tick is executing on a script thread of the VM.
  let Some((_depth, ())) =
    (unsafe { NativeDepth::enter(|thread| current_script_supports(thread, output).then_some(())) })
  else {
    return;
  };
  call();
}

fn animation_data(data: &AnimationData, call: &mut dyn FnMut(u64)) {
  if !IN_TICK.get() {
    return;
  }
  let Some(types) = SCRIPT_TYPES.get() else { return };
  // SAFETY: registration verified the code and the tick runs on the VM's current script thread.
  let Some((_depth, descriptor)) = (unsafe { NativeDepth::enter(|thread| types.animation_data(thread)) }) else {
    return;
  };
  // SAFETY: the descriptor and read gate were checked on this thread and the native depth guard keeps roots active.
  unsafe { crate::managed::with_animation_object(descriptor, data, call) };
}

pub(crate) struct GpsTypes {
  pub request: *const u8,
  pub flags: *const u8,
  pub destination: *const u8,
  pub vector: Option<*const u8>,
}

pub(crate) fn with_gps_types<T>(destination: &GpsDestination, call: impl FnOnce(GpsTypes) -> T) -> Option<T> {
  if !in_tick() {
    return None;
  }
  let types = SCRIPT_TYPES.get()?;
  // SAFETY: registration verified native roots, and the VM tick has its current script and GC read gate.
  let (_depth, descriptors) = unsafe { NativeDepth::enter(|thread| types.gps(thread, destination)) }?;
  Some(call(descriptors))
}

pub(crate) fn with_native_roots<T>(call: impl FnOnce() -> T) -> Option<T> {
  if !in_tick() || SCRIPT_TYPES.get().is_none() {
    return None;
  }
  // SAFETY: registration verified the root scanner and the active tick has the VM's TLS.
  let (_depth, ()) = unsafe { NativeDepth::enter(|_| Some(())) }?;
  Some(call())
}

struct NativeDepth {
  counter: *mut i32,
  previous: i32,
}

impl NativeDepth {
  /// # Safety
  /// The caller is in the tick on a script thread of the game, whose TLS accesses have been verified.
  unsafe fn enter<T>(resolve: impl FnOnce(*const u8) -> Option<T>) -> Option<(Self, T)> {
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
    let resolved = resolve(unsafe { current_script(tls) }?)?;
    // SAFETY: the TLS counter is owned by this thread and its address remains valid through the callback.
    let previous = unsafe { counter.read() };
    if !(0..i32::MAX).contains(&previous) {
      return None;
    }
    // SAFETY: the VM uses the same counter to decide whether to capture this native stack before GC.
    unsafe { ptr::write(counter, previous + 1) };
    Some((Self { counter, previous }, resolved))
  }
}

/// # Safety
/// `tls` is the game TLS of the script thread the tick is on.
unsafe fn current_script(tls: *const u8) -> Option<*const u8> {
  // SAFETY: build 1.0.2.1 lookup 0x144F61F00 reads the current script through this TLS field.
  let script = unsafe { tls.add(0x1478).cast::<*const u8>().read() };
  if script.is_null() {
    return None;
  }
  // SAFETY: the current context holds its live script thread at +8.
  let thread = unsafe { script.add(8).cast::<*const u8>().read() };
  if thread.is_null() {
    return None;
  }
  // SAFETY: 0x144F61F00 gets the current thread's registry ID at +0x348.
  (unsafe { thread.add(0x348).cast::<u32>().read() } != 0).then_some(thread)
}

/// # Safety
/// `thread` is the active script thread, with the VM read gate held.
unsafe fn current_script_supports(thread: *const u8, output: ManagedOutput) -> bool {
  match output {
    ManagedOutput::FactionTrace => true,
    ManagedOutput::GamerDetails | ManagedOutput::NetworkRecordDetails => crate::managed_text::available(output),
    ManagedOutput::NetworkEntryGroupDetails if !crate::network_group_text::available() => false,
    // SAFETY: this is the live script thread the tick is on, with its VM read gate held.
    ManagedOutput::CombatContext
    | ManagedOutput::VariantRegistry
    | ManagedOutput::OutfitCounts
    | ManagedOutput::NetworkEntryGroupDetails => SCRIPT_TYPES
      .get()
      .is_some_and(|types| unsafe { types.available(thread, output) }),
  }
}

#[derive(Clone, Copy)]
struct TypeLayout {
  hash: u64,
  bytes: u16,
  gc: u64,
}

impl ScriptTypes {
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
        if SCRIPT_TYPES.set(types).is_err() {
          tracing::warn!("script type lookup is already registered");
        }
      }
      Err(error) => tracing::warn!(%error, "script type lookup is unavailable on this image"),
    }
  }

  /// # Safety
  /// The thread is the registered active script on this OS thread, with the VM read gate held.
  unsafe fn available(&self, thread: *const u8, output: ManagedOutput) -> bool {
    let (hash, bytes, gc) = match output {
      ManagedOutput::CombatContext | ManagedOutput::VariantRegistry => (0xFB9E_D3D4_10ED_B0D9, 4u16, 33),
      ManagedOutput::OutfitCounts => (0xACDB_F465_B568_F414, 8u16, 65),
      // Core program 0x48391B87 type 3541, with a single reference in the middle of each element.
      ManagedOutput::NetworkEntryGroupDetails => (0xDEB3_F814_A747_B2BE, 24u16, 0x201B),
      ManagedOutput::FactionTrace | ManagedOutput::GamerDetails | ManagedOutput::NetworkRecordDetails => return false,
    };
    // SAFETY: the caller established an active script thread and the VM read gate.
    unsafe {
      self.descriptor(
        thread,
        TypeLayout { hash, bytes, gc },
        output == ManagedOutput::CombatContext,
      )
    }
    .is_some()
  }

  /// # Safety
  /// The thread is the registered active script on this OS thread, with the VM read gate held.
  unsafe fn animation_data(&self, thread: *const u8) -> Option<*const u8> {
    // Core program 0x48391B87 type 32, allocated by program 0xDA8B7054 at PC 0x0123BF.
    let layout = TypeLayout {
      hash: 0x0166_6BEF_06C0_E884,
      bytes: AnimationData::PAYLOAD_BYTES as u16,
      gc: 0x481,
    };
    // SAFETY: the caller established an active script thread and the VM read gate.
    let descriptor = unsafe { self.descriptor(thread, layout, false) }?;
    // SAFETY: the program retains the descriptor. The allocator at 0x145369284 gets log2 alignment from +0x72.
    (unsafe { descriptor.add(0x72).read() } == 4).then_some(descriptor)
  }

  /// # Safety
  /// The thread is the registered active script, with the VM read gate held on this OS thread.
  unsafe fn gps(&self, thread: *const u8, destination: &GpsDestination) -> Option<GpsTypes> {
    // Core program 0x48391B87 types 1042, 3763, 2420, 2460, 1359 and 2195, respectively.
    let find = |hash, bytes, gc, alignment| {
      // SAFETY: the caller established the current script thread and keeps its GC read gate.
      let descriptor = unsafe { self.descriptor(thread, TypeLayout { hash, bytes, gc }, false) }?;
      // SAFETY: the live program retains the descriptor. The allocator reads log2 alignment at +0x72.
      (unsafe { descriptor.add(0x72).read() } == alignment).then_some(descriptor)
    };
    let layout = match destination {
      GpsDestination::Position { .. } => (0x97EA_D593_B2EF_6F44, 32, 0x101, 4),
      GpsDestination::Blip { .. } => (0x9AC0_DF4C_4726_D556, 8, 0x41, 2),
      GpsDestination::Points { .. }
      | GpsDestination::WaypointRecording { .. }
      | GpsDestination::AssistedWaypointRecording { .. } => (0x53F3_CB59_0A04_10EC, 24, 0x401B, 3),
    };
    let vector = if matches!(
      destination,
      GpsDestination::Points { .. } | GpsDestination::AssistedWaypointRecording { .. }
    ) {
      let descriptor = find(0x8A2B_79B6_2C89_F639, 16, 0x81, 4)?;
      // SAFETY: the descriptor is live. 0x1451A42F0 tests these flags to select the value-array allocator.
      if unsafe { descriptor.add(0x6C).read() } & 0x1C == 0 {
        return None;
      }
      Some(descriptor)
    } else {
      None
    };
    Some(GpsTypes {
      request: find(0x3FF9_9385_317D_F79E, 48, 0x30033, 3)?,
      flags: find(0xEDF9_4EC9_3672_139A, 56, 0x1C1, 3)?,
      destination: find(layout.0, layout.1, layout.2, layout.3)?,
      vector,
    })
  }

  /// # Safety
  /// The thread is the registered active script on this OS thread, with the VM read gate held.
  unsafe fn descriptor(&self, thread: *const u8, layout: TypeLayout, cached_combat: bool) -> Option<*const u8> {
    // SAFETY: build 1.0.2.1 script thread vtable 0x146308290 has the always-true predicate at +0x58.
    // 0x144F61E80 only supplies the thread ID for an eligible thread, and ignores state 7.
    let pool_thread = unsafe { thread.cast::<usize>().read() } == self.thread_vtable;
    if !pool_thread || unsafe { thread.add(0x344).read() } >= 4 {
      return None;
    }
    // SAFETY: serializer 0x142E88E50 reads its descriptor cache and the retained program from this thread.
    let (cached, program) = unsafe {
      (
        thread.add(0x268).cast::<*const u8>().read(),
        thread.add(0x270).cast::<*const u8>().read(),
      )
    };
    let descriptor = if cached_combat && !cached.is_null() {
      cached
    } else {
      // SAFETY: the active thread retains the linked program. This vtable's import accessor is read-only.
      if program.is_null() || unsafe { program.cast::<usize>().read() } != self.program_vtable {
        return None;
      }
      // SAFETY: the program, its imports, and the code and ABI of the read-only lookup have been verified.
      unsafe { (self.find_type)(program, layout.hash) }
    };
    if descriptor.is_null() {
      return None;
    }
    // SAFETY: a cached or resolved descriptor remains live with the active program.
    let matches = unsafe {
      descriptor.add(0x10).cast::<u64>().read() == layout.hash
        && descriptor.add(0x70).cast::<u16>().read() == layout.bytes
        && descriptor.add(8).cast::<u64>().read() == layout.gc
    };
    matches.then_some(descriptor)
  }
}

impl Drop for NativeDepth {
  fn drop(&mut self) {
    // SAFETY: the guard runs on the same thread and restores the counter it advanced on entry.
    unsafe { self.counter.write(self.previous) };
  }
}
