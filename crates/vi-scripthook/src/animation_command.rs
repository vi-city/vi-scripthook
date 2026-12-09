//! Calls the verified engine builders and retains both VM classes with host-owned roots.

#![allow(unsafe_code)]

use std::{
  hint::black_box,
  mem,
  ptr::{self, NonNull},
  sync::{
    OnceLock,
    atomic::{AtomicI32, Ordering},
  },
};

use vi_core::{animation_command as abi, pe::ImageView, vm};
use vi_natives::{
  Vector3,
  animation_command::{
    self as api, AnimationCommand, AnimationCommandSource, CommandRoot, DirectionCommand, Error, ExtendedControls,
    SourceRoot, SourceSetting,
  },
};
use vi_process::memory;

use crate::{managed::Held, native_scope};

type Allocate = unsafe extern "win64" fn(usize) -> *mut u8;
type Free = unsafe extern "win64" fn(*mut u8, usize);
type Init = unsafe extern "win64" fn(*mut u8);
type DropNode = unsafe extern "win64" fn(*mut u8, u32);
type InitAction = unsafe extern "win64" fn(*mut u8, u8);
type CopyAction = unsafe extern "win64" fn(*mut u8, &abi::ConstructorArgs);
type Attach = unsafe extern "win64" fn(*mut u8, *mut u8);
type SetScalar = unsafe extern "win64" fn(*mut u8, f32);
type SetPair = unsafe extern "win64" fn(*mut u8, &[f32; 2]);
type SetVector = unsafe extern "win64" fn(*mut u8, &Vector3);
type AllocateVm = unsafe extern "win64" fn(*mut usize, usize);
type PinVm = unsafe extern "win64" fn(usize) -> i32;
type UnpinVm = unsafe extern "win64" fn(i32);

struct Engine {
  base: usize,
  source_init: Init,
  allocate: Allocate,
  free: Free,
  init_node: Init,
  drop_node: DropNode,
  init_action: InitAction,
  copy_base: CopyAction,
  copy_extended: CopyAction,
  attach: Attach,
  set_pair: SetPair,
  set_vector: SetVector,
  scalars: [(u8, SetScalar); abi::SCALAR.len()],
  allocate_vm: AllocateVm,
  pin_vm: PinVm,
  unpin_vm: UnpinVm,
}

static ENGINE: OnceLock<Engine> = OnceLock::new();

pub(crate) fn register(base: usize, image: &ImageView<'_>, handlers: [Option<u32>; 3]) {
  if handlers != [abi::SOURCE_HANDLER, abi::DIRECTION_HANDLER, abi::EXTENDED_HANDLER].map(|r| Some(r.0))
    || !abi::supported(image)
    || vm::native_stack_roots(image).is_err()
  {
    tracing::warn!("animation command constructors are unavailable on this image");
    return;
  }
  // SAFETY: all routines were checked against their build 1.0.2.1 instructions and call sites.
  let engine = unsafe { Engine::new(base) };
  if ENGINE.set(engine).is_ok()
    && let Err(error) = api::set_source_maker(create_source)
  {
    tracing::warn!(%error, "animation command source registration rejected");
  }
}

impl Engine {
  unsafe fn new(base: usize) -> Self {
    let at = |r: abi::Routine| base + r.0 as usize;
    // SAFETY: the caller verified the addresses and the image remains mapped.
    unsafe {
      Self {
        base,
        source_init: mem::transmute::<usize, Init>(at(abi::SOURCE_INIT)),
        allocate: mem::transmute::<usize, Allocate>(at(abi::ALLOCATE_NATIVE)),
        free: mem::transmute::<usize, Free>(at(abi::FREE_NATIVE)),
        init_node: mem::transmute::<usize, Init>(at(abi::INIT_NODE)),
        drop_node: mem::transmute::<usize, DropNode>(at(abi::DROP_NODE)),
        init_action: mem::transmute::<usize, InitAction>(at(abi::INIT_ACTION)),
        copy_base: mem::transmute::<usize, CopyAction>(at(abi::COPY_BASE)),
        copy_extended: mem::transmute::<usize, CopyAction>(at(abi::COPY_EXTENDED)),
        attach: mem::transmute::<usize, Attach>(at(abi::COMMAND_ATTACH)),
        set_pair: mem::transmute::<usize, SetPair>(at(abi::SET_PAIR)),
        set_vector: mem::transmute::<usize, SetVector>(at(abi::SET_VECTOR)),
        scalars: abi::SCALAR.map(|(slot, routine)| (slot, mem::transmute::<usize, SetScalar>(at(routine)))),
        allocate_vm: mem::transmute::<usize, AllocateVm>(at(abi::ALLOCATE_VM)),
        pin_vm: mem::transmute::<usize, PinVm>(at(abi::PIN_VM)),
        unpin_vm: mem::transmute::<usize, UnpinVm>(at(abi::UNPIN_VM)),
      }
    }
  }

  fn at(&self, rva: u32) -> usize {
    self.base + rva as usize
  }

  fn descriptor(&self, kind: abi::ManagedType) -> Result<usize, Error> {
    let descriptor = self.at(kind.descriptor);
    if read(descriptor + 8).map(u64::from_le_bytes) != Some(kind.gc)
      || read(descriptor + 16).map(u64::from_le_bytes) != Some(kind.hash)
      || read(descriptor + 24).map(u32::from_le_bytes) != Some(kind.name)
      || read(descriptor + 0x70).map(u16::from_le_bytes) != Some(kind.bytes)
      || read(descriptor + 0x72) != Some([kind.alignment_log2])
      || read(descriptor + 0x98).is_none_or(|bytes| usize::from_le_bytes(bytes) == 0)
    {
      return Err(Error::Unavailable);
    }
    Ok(descriptor)
  }

  fn valid(&self, object: usize, kind: abi::ManagedType) -> bool {
    read(object).map(usize::from_le_bytes) == Some(self.at(kind.descriptor))
      && read(object + 8).map(usize::from_le_bytes) == Some(self.at(kind.vtable))
  }

  fn rooted(&self, kind: abi::ManagedType, initialize: impl FnOnce(*mut u8)) -> Result<Held, Error> {
    let descriptor = self.descriptor(kind)?;
    let mut object = 0usize;
    // SAFETY: the caller is in the VM root scope and the installed descriptor was checked above.
    unsafe { (self.allocate_vm)(&raw mut object, descriptor) };
    if object == 0 {
      return Err(Error::Allocation);
    }
    if read(object).map(usize::from_le_bytes) != Some(descriptor) {
      return Err(Error::InvalidObject);
    }
    // SAFETY: the collector can see object on this native stack, and the pin holds it through initialization.
    let pin = unsafe { (self.pin_vm)(object) };
    initialize((object + 8) as *mut u8);
    let held = if self.valid(object, kind) {
      Held::new(object).ok_or(Error::RootUnavailable)
    } else {
      Err(Error::InvalidObject)
    };
    // SAFETY: this call releases the pin on the same VM thread.
    unsafe { (self.unpin_vm)(pin) };
    black_box(&object);
    held
  }

  fn source(&'static self, settings: &[SourceSetting]) -> Result<AnimationCommandSource, Error> {
    let root = self.rooted(abi::SOURCE, |payload| {
      // SAFETY: rooted supplies an initialized header and a writable 240-byte payload of the source type.
      unsafe { (self.source_init)(payload) };
      for setting in settings {
        self.set(payload, *setting);
      }
    })?;
    Ok(AnimationCommandSource::new(Source { engine: self, root }))
  }

  fn set(&self, payload: *mut u8, setting: SourceSetting) {
    // SAFETY: payload belongs to the pinned command source, values passed the Rust boundary checks,
    // and the scalar slot table and aligned vector setter were checked when this host was registered.
    unsafe {
      match setting {
        SourceSetting::AngleFromDirection(pair) => (self.set_pair)(payload, &pair),
        SourceSetting::Direction(vector) => (self.set_vector)(payload, &vector),
        SourceSetting::Scalar { slot, value } => {
          if let Some((_, set)) = self.scalars.iter().find(|(id, _)| *id == slot) {
            set(payload, value);
          }
        }
      }
    }
  }

  fn block(&self, size: usize) -> Result<Allocation<'_>, Error> {
    // SAFETY: size is the verified 48-, 320- or 400-byte request.
    let addr = NonNull::new(unsafe { (self.allocate)(size) }).ok_or(Error::Allocation)?;
    // SAFETY: addr owns this uninitialized native allocation. Zero unused bytes before the game fills its fields.
    unsafe { ptr::write_bytes(addr.as_ptr(), 0, size) };
    Ok(Allocation {
      engine: self,
      addr,
      size,
    })
  }

  fn normalize(&self, direction: Vector3) -> [f32; 4] {
    #[repr(C, align(16))]
    struct Scratch {
      unused: [u8; 16],
      lanes: [f32; 4],
    }
    let mut scratch = Scratch {
      unused: [0; 16],
      lanes: [0.0; 4],
    };
    // SAFETY: the vector worker only writes its normalized result at +16 of this aligned scratch record.
    unsafe { (self.set_vector)((&raw mut scratch).cast(), &direction) };
    scratch.lanes
  }

  fn command(
    &'static self,
    source: &Held,
    args: DirectionCommand,
    extended: Option<ExtendedControls>,
  ) -> Result<AnimationCommand, Error> {
    let node = self.block(48)?;
    let action = self.block(if extended.is_some() { 400 } else { 320 })?;
    let source = source
      .at()
      .filter(|&object| self.valid(object, abi::SOURCE))
      .ok_or(Error::InvalidObject)?;
    let source_values = source + 24;
    if !source_values.is_multiple_of(16) {
      return Err(Error::InvalidObject);
    }
    let spec = abi::ConstructorArgs::new(
      source_values,
      args.keys,
      args.blend,
      args.options,
      args.directions.map(|v| self.normalize(v)),
      extended,
    );
    // SAFETY: the source root resolves inside this VM scope and the aligned action is the correct size.
    // After the copy the node owns the action and releases it with its deleting destructor.
    let node = unsafe {
      self.initialize_action(action.addr.as_ptr(), &spec, extended.is_some());
      self.initialize_node(node, action.transfer().as_ptr(), args.mode, args.enabled)
    };
    let root = self.rooted(abi::COMMAND, |payload| {
      // SAFETY: the command wrapper retains the live node at a second reference before Node drops.
      unsafe { (self.attach)(payload, node.addr.as_ptr()) };
    })?;
    Ok(AnimationCommand::new(Command { engine: self, root }))
  }

  unsafe fn initialize_action(&self, action: *mut u8, spec: &abi::ConstructorArgs, extended: bool) {
    // SAFETY: action is a verified-size owned allocation and spec contains the aligned source and values
    // consumed at 0x145E86770 and 0x145E864B0. The base initializer zeros the retained-reference slot.
    unsafe {
      action.cast::<usize>().write(self.at(abi::BASE_ACTION_VTABLE));
      (self.init_action)(action.add(16), 0);
      if extended {
        action.cast::<usize>().write(self.at(abi::EXTENDED_VTABLE));
        (self.copy_extended)(action, spec);
      } else {
        action.cast::<usize>().write(self.at(abi::DIRECTION_VTABLE));
        (self.copy_base)(action, spec);
        action.add(272).cast::<[u32; 3]>().write(spec.direction_options());
        action.add(288).cast::<[[f32; 4]; 2]>().write(spec.directions);
      }
    }
  }

  unsafe fn initialize_node<'a>(&'a self, node: Allocation<'a>, action: *mut u8, mode: u32, enabled: bool) -> Node<'a> {
    let addr = node.transfer();
    // SAFETY: 0x14172C920 initializes this owned 48-byte node and takes ownership of the initialized action.
    unsafe {
      let node = addr.as_ptr();
      (self.init_node)(node);
      node.cast::<usize>().write(self.at(abi::NODE_VTABLE));
      node.add(24).cast::<u32>().write(mode);
      node.add(32).cast::<*mut u8>().write(action);
      node.add(40).write(u8::from(enabled));
    }
    Node { engine: self, addr }
  }
}

struct Allocation<'a> {
  engine: &'a Engine,
  addr: NonNull<u8>,
  size: usize,
}

impl Allocation<'_> {
  fn transfer(self) -> NonNull<u8> {
    let addr = self.addr;
    mem::forget(self);
    addr
  }
}

impl Drop for Allocation<'_> {
  fn drop(&mut self) {
    // SAFETY: this allocation was not transferred, and the matching deallocator takes its original size.
    unsafe { (self.engine.free)(self.addr.as_ptr(), self.size) };
  }
}

struct Node<'a> {
  engine: &'a Engine,
  addr: NonNull<u8>,
}

impl Drop for Node<'_> {
  fn drop(&mut self) {
    let addr = self.addr.as_ptr();
    // SAFETY: the node owns a native reference and its counter is aligned at +16 until that reference is dropped.
    let counter = unsafe { AtomicI32::from_ptr(addr.add(16).cast::<i32>()) };
    if counter.fetch_sub(1, Ordering::AcqRel) == 1 {
      // SAFETY: the last reference owns the node and the destructor releases both node and action.
      unsafe { (self.engine.drop_node)(addr, 1) };
    }
  }
}

struct Source {
  engine: &'static Engine,
  root: Held,
}

impl SourceRoot for Source {
  fn is_valid(&self) -> bool {
    is_valid(self.engine, &self.root, abi::SOURCE)
  }

  fn command(&self, args: DirectionCommand, extended: Option<ExtendedControls>) -> Result<AnimationCommand, Error> {
    native_scope::with_native_roots(|| self.engine.command(&self.root, args, extended)).ok_or(Error::Unavailable)?
  }
}

struct Command {
  engine: &'static Engine,
  root: Held,
}

impl CommandRoot for Command {
  fn is_valid(&self) -> bool {
    is_valid(self.engine, &self.root, abi::COMMAND)
  }
}

fn is_valid(engine: &Engine, root: &Held, kind: abi::ManagedType) -> bool {
  native_scope::in_tick() && root.at().is_some_and(|object| engine.valid(object, kind))
}

fn create_source(settings: &[SourceSetting]) -> Result<AnimationCommandSource, Error> {
  let engine = ENGINE.get().ok_or(Error::Unavailable)?;
  native_scope::with_native_roots(|| engine.source(settings)).ok_or(Error::Unavailable)?
}

fn read<const N: usize>(at: usize) -> Option<[u8; N]> {
  let mut bytes = [0; N];
  memory::read(at, &mut bytes).then_some(bytes)
}
