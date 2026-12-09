//! Builds and roots the VM's animation record using verified engine constructors.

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

use vi_core::{animation_record as layout, pe::ImageView, vm};
use vi_natives::animation_record::{self as api, AnimationRecord, CreateError, PackedEntry, RecordRoot};
use vi_process::memory;

use crate::{managed::Held, native_scope};

type Allocate = unsafe extern "win64" fn(usize) -> *mut u8;
type Unary = unsafe extern "win64" fn(*mut u8);
type View = unsafe extern "win64" fn(*mut u8, u32, *const PackedEntry, u32);
type Build = unsafe extern "win64" fn(*mut u8, *mut u8);
type Link = unsafe extern "win64" fn(*mut u8, *mut u8, *mut u8, u32, u8);
type AllocateVm = unsafe extern "win64" fn(*mut usize, usize);
type AttachVm = unsafe extern "win64" fn(usize, *mut u8, u8);
type PinVm = unsafe extern "win64" fn(usize) -> i32;
type UnpinVm = unsafe extern "win64" fn(i32);

struct Engine {
  descriptor: usize,
  vtable: usize,
  allocate: Allocate,
  free: Unary,
  init_outer: Unary,
  init_inner: Unary,
  init_view: View,
  build_inner: Build,
  link: Link,
  destroy_outer: Unary,
  destroy_inner: Unary,
  allocate_vm: AllocateVm,
  attach_vm: AttachVm,
  pin_vm: PinVm,
  unpin_vm: UnpinVm,
}

static ENGINE: OnceLock<Engine> = OnceLock::new();

pub(crate) fn register(base: usize, image: &ImageView<'_>, handler: Option<u32>) {
  let Some(rvas) = layout::routines(image).filter(|rvas| Some(rvas.handler) == handler) else {
    tracing::warn!("animation record construction is unavailable on this image");
    return;
  };
  if vm::native_stack_roots(image).is_err() {
    return;
  }
  // SAFETY: the scanned handler and each helper match the verified build and their original call-site ABIs.
  let engine = unsafe { Engine::from_rvas(base, &rvas) };
  if ENGINE.set(engine).is_err() {
    return;
  }
  if let Err(error) = api::set_maker(create) {
    tracing::warn!(%error, "animation record maker registration rejected");
  }
}

impl Engine {
  unsafe fn from_rvas(base: usize, rvas: &layout::RecordRvas) -> Self {
    let at = |rva: u32| base + rva as usize;
    // SAFETY: the caller verified these entry points and the image remains mapped.
    unsafe {
      Self {
        descriptor: at(layout::DESCRIPTOR),
        vtable: at(layout::PAYLOAD_VTABLE),
        allocate: mem::transmute::<usize, Allocate>(at(rvas.allocate)),
        free: mem::transmute::<usize, Unary>(at(rvas.free)),
        init_outer: mem::transmute::<usize, Unary>(at(rvas.init_outer)),
        init_inner: mem::transmute::<usize, Unary>(at(rvas.init_inner)),
        init_view: mem::transmute::<usize, View>(at(rvas.init_view)),
        build_inner: mem::transmute::<usize, Build>(at(rvas.build_inner)),
        link: mem::transmute::<usize, Link>(at(rvas.link)),
        destroy_outer: mem::transmute::<usize, Unary>(at(rvas.destroy_outer)),
        destroy_inner: mem::transmute::<usize, Unary>(at(rvas.destroy_inner)),
        allocate_vm: mem::transmute::<usize, AllocateVm>(at(rvas.allocate_vm)),
        attach_vm: mem::transmute::<usize, AttachVm>(at(rvas.attach_vm)),
        pin_vm: mem::transmute::<usize, PinVm>(at(rvas.pin_vm)),
        unpin_vm: mem::transmute::<usize, UnpinVm>(at(rvas.unpin_vm)),
      }
    }
  }

  fn check_type(&self) -> Result<(), CreateError> {
    // Registration at 0x143EE4370 stores these two hashes and the 32-byte payload descriptor.
    let hash = read(self.descriptor + 0x10).map(u64::from_le_bytes);
    let name = read(self.descriptor + 0x18).map(u32::from_le_bytes);
    let bytes = read(self.descriptor + 0x70).map(u16::from_le_bytes);
    if hash == Some(layout::DESCRIPTOR_HASH)
      && name == Some(layout::DESCRIPTOR_NAME)
      && bytes == Some(layout::PAYLOAD_BYTES)
    {
      Ok(())
    } else {
      Err(CreateError::Unavailable)
    }
  }

  fn valid_object(&self, address: usize) -> bool {
    let descriptor = read(address).map(usize::from_le_bytes);
    let vtable = read(address + 8).map(usize::from_le_bytes);
    descriptor == Some(self.descriptor) && vtable == Some(self.vtable)
  }

  fn block(&self, kind: BlockKind) -> Result<Block<'_>, CreateError> {
    let (bytes, init) = match kind {
      BlockKind::Outer => (64, self.init_outer),
      BlockKind::Inner => (72, self.init_inner),
    };
    // SAFETY: the native allocates these sizes with this allocator and the matching initializer owns the block.
    let address = NonNull::new(unsafe { (self.allocate)(bytes) }).ok_or(CreateError::Allocation)?;
    // SAFETY: address owns the engine allocation of the exact initializer size.
    unsafe { init(address.as_ptr()) };
    Ok(Block {
      engine: self,
      address: Some(address),
      kind,
    })
  }

  fn make(&'static self, entries: &[PackedEntry]) -> Result<AnimationRecord, CreateError> {
    self.check_type()?;
    let outer = self.block(BlockKind::Outer)?;
    let inner = self.block(BlockKind::Inner)?;
    let mut view = [0u128; 4];
    let view = view.as_mut_ptr().cast::<u8>();
    // SAFETY: the helpers consume a 64-byte view and the initialized 12-byte entries synchronously.
    // The link takes its own reference to the inner block and allocates the outer record's data.
    unsafe {
      (self.init_view)(view, entries.len() as u32, entries.as_ptr(), 0);
      (self.build_inner)(view, inner.ptr());
      (self.link)(outer.ptr(), inner.ptr(), ptr::null_mut(), 0, 0);
    }
    drop(inner);
    outer.initialize_data()?;
    self.root(outer)
  }

  fn root(&'static self, mut outer: Block<'_>) -> Result<AnimationRecord, CreateError> {
    let mut object = 0usize;
    // SAFETY: the native root scope is active and the VM has registered this descriptor.
    unsafe { (self.allocate_vm)(&raw mut object, self.descriptor) };
    if object == 0 {
      return Err(CreateError::Allocation);
    }
    if read(object).map(usize::from_le_bytes) != Some(self.descriptor) {
      return Err(CreateError::InvalidObject);
    }
    // SAFETY: object has the verified descriptor. The native pins it while constructing this payload.
    let pin = unsafe { (self.pin_vm)(object) };
    // SAFETY: the initialized 64-byte outer record transfers to the VM wrapper at object+8.
    unsafe { (self.attach_vm)(object + 8, outer.transfer(), 1) };
    let held = if self.valid_object(object) {
      Held::new(object).ok_or(CreateError::RootUnavailable)
    } else {
      Err(CreateError::InvalidObject)
    };
    // SAFETY: this releases only the temporary pin acquired on the current VM thread.
    unsafe { (self.unpin_vm)(pin) };
    black_box(&object);
    Ok(AnimationRecord::new(RootedRecord {
      engine: self,
      held: held?,
    }))
  }
}

#[derive(Clone, Copy)]
enum BlockKind {
  Outer,
  Inner,
}

struct Block<'a> {
  engine: &'a Engine,
  address: Option<NonNull<u8>>,
  kind: BlockKind,
}

impl Block<'_> {
  fn ptr(&self) -> *mut u8 {
    self
      .address
      .expect("the block has its allocation until transfer")
      .as_ptr()
  }

  fn initialize_data(&self) -> Result<(), CreateError> {
    let this = self.ptr() as usize;
    let data = read(this).map(usize::from_le_bytes).filter(|&address| address != 0);
    let bytes = read(this + 56).map(u32::from_le_bytes).ok_or(CreateError::Allocation)? as usize;
    let data = data
      .filter(|&address| (32..=32 + layout::MAX_DWORDS * 4).contains(&bytes) && memory::is_readable(address, bytes))
      .ok_or(CreateError::Allocation)?;
    // SAFETY: link allocated this owned mutable span. It is initialized to 0xff as in 0x14521D420.
    unsafe { ptr::write_bytes(data as *mut u8, 0xFF, bytes) };
    Ok(())
  }

  fn transfer(&mut self) -> *mut u8 {
    self.address.take().expect("an allocation transfers once").as_ptr()
  }
}

impl Drop for Block<'_> {
  fn drop(&mut self) {
    let Some(address) = self.address else { return };
    let (offset, destroy) = match self.kind {
      BlockKind::Outer => (48, self.engine.destroy_outer),
      BlockKind::Inner => (32, self.engine.destroy_inner),
    };
    let object = address.as_ptr();
    // SAFETY: we own one native reference, and the constructors initialize the aligned count at this offset.
    let counter = unsafe { AtomicI32::from_ptr(object.add(offset).cast::<i32>()) };
    if counter.fetch_sub(1, Ordering::AcqRel) == 1 {
      // SAFETY: this was the last native reference, so the matching destructor and allocator own the object.
      unsafe {
        destroy(object);
        (self.engine.free)(object);
      }
    }
  }
}

struct RootedRecord {
  engine: &'static Engine,
  held: Held,
}

impl RecordRoot for RootedRecord {
  fn is_valid(&self) -> bool {
    native_scope::in_tick() && self.held.at().is_some_and(|address| self.engine.valid_object(address))
  }
}

fn create(entries: &[PackedEntry]) -> Result<AnimationRecord, CreateError> {
  let engine = ENGINE.get().ok_or(CreateError::Unavailable)?;
  native_scope::with_native_roots(|| engine.make(entries)).ok_or(CreateError::Unavailable)?
}

fn read<const N: usize>(at: usize) -> Option<[u8; N]> {
  let mut bytes = [0; N];
  memory::read(at, &mut bytes).then_some(bytes)
}
