//! Objects of the game's script VM that the scripthook holds or makes: the task an async command returns, and the
//! source of the cancellation token it is given.
//!
//! The VM has a collector, which frees what nothing refers to and may move what it keeps. An address alone is
//! nothing it knows of, so an object is held by a handle. The engine's own handle of a task that has not ended does
//! not hold it: it is of a kind the collector clears once nothing else refers to the object, and a task held by
//! one such alone was gone by the next look at it (in the game, 2026-12-09). In the game's scripts the script that
//! waits for a task is what holds it; here it is a handle of the kind that does.
//!
//! All of build 1.0.2.1, read in IDA. A heap of the VM has its table of handles at +0x1588: blocks of 64 bytes, one
//! for each kind of handle, which a handle names in its lowest four bits (0xC18C80). Kind 0 is the engine's for a
//! task (0x1ACDD30), and kind 2 the one that holds (0x131DB20; a task and a source were, in the game). A block has the
//! address of its slots at +0x08, how many at +0x10 and how large each is at +0x14; the table's own number is at
//! +0x248. A slot holds the object's address in its low 56 bits, and a handle is that number in the top bits over the
//! slot's index times 16 and its kind, with the highest bit set (0x139B640, 0x976FC0). A handle is given back under the
//! lock at +0x88 of the heap's state, told the byte at +0x81 of it, as where the engine gives back a task's (0xD97560).
//!
//! `System.Threading.CancellationTokenSource` is the VM's own type 60. A token is its source: `get_Token` returns
//! the object it is given (0x3DF4570), so the cell an async command takes as its token is the source's address.
//! The VM's own methods are handlers as the game's commands are, with the object as the first cell.
//!
//! `unsafe`: the game's functions are called through pointers.

#![allow(unsafe_code)]

use std::{hint::black_box, mem, ptr, sync::OnceLock};

use vi_core::{
  call::{self, Handler},
  places::Managed,
};
use vi_natives::AnimationData;
use vi_process::memory;

/// The scripts' heap among the VM's: the one the game's scheduler makes current before it runs its script threads
/// (0x29ECFF0).
const SCRIPTS: usize = 2;
const HANDLES: usize = 0x1588;
const BLOCK: usize = 0x40;
/// The kind of handle that holds its object, which is also the number of its block.
const HOLDING: u32 = 2;
const SLOTS: usize = 0x08;
const CAPACITY: usize = 0x10;
const SLOT: usize = 0x14;
const TABLE_NUMBER: usize = 0x248;
const HANDLE: u32 = 0x8000_0000;
const ADDRESS: u64 = 0x00FF_FFFF_FFFF_FFFF;
const STATE_LATER: usize = 0x81;
const STATE_LOCK: usize = 0x88;
const TYPE: usize = 136;
const SOURCE: usize = 60;

type NewObject = unsafe extern "win64" fn(*mut usize, usize);
type TakeHandle = unsafe extern "win64" fn(usize, *mut usize, u32) -> u32;
type ReleaseHandle = unsafe extern "win64" fn(usize, u32, u32);
type Lock = unsafe extern "win64" fn(usize);

pub struct Vm {
  new_object: NewObject,
  take_handle: TakeHandle,
  release_handle: ReleaseHandle,
  lock: Lock,
  unlock: Lock,
  /// Where the pointer to the scripts' heap is, and to what is known of its state.
  heap: usize,
  state: usize,
  /// Where the VM keeps what it knows of its own types, 136 bytes each.
  types: usize,
  source_new: Handler,
  source_cancel: Handler,
  source_dispose: Handler,
}

static VM: OnceLock<Vm> = OnceLock::new();

fn word(at: usize) -> Option<u32> {
  let mut bytes = [0; 4];
  memory::read(at, &mut bytes).then(|| u32::from_le_bytes(bytes))
}

fn address(at: usize) -> Option<usize> {
  let mut bytes = [0; 8];
  memory::read(at, &mut bytes)
    .then(|| usize::from_le_bytes(bytes))
    .filter(|address| *address != 0)
}

/// Names the VM the objects are held and made in. Once: `false` where it was named already.
///
/// # Safety
///
/// `managed` must be where those functions and tables are in the game's image at `image`.
pub unsafe fn set(image: usize, managed: Managed) -> bool {
  let at = |rva: u32| image + rva as usize;
  // SAFETY: the caller vouches that these are the functions, which have these signatures.
  let vm = unsafe {
    Vm {
      new_object: mem::transmute::<usize, NewObject>(at(managed.new_object)),
      take_handle: mem::transmute::<usize, TakeHandle>(at(managed.take_handle)),
      release_handle: mem::transmute::<usize, ReleaseHandle>(at(managed.release_handle)),
      lock: mem::transmute::<usize, Lock>(at(managed.lock)),
      unlock: mem::transmute::<usize, Lock>(at(managed.unlock)),
      heap: at(managed.heaps) + SCRIPTS * size_of::<usize>(),
      state: at(managed.heap_states) + SCRIPTS * size_of::<usize>(),
      types: at(managed.builtin_types),
      source_new: mem::transmute::<usize, Handler>(at(managed.source_new)),
      source_cancel: mem::transmute::<usize, Handler>(at(managed.source_cancel)),
      source_dispose: mem::transmute::<usize, Handler>(at(managed.source_dispose)),
    }
  };
  VM.set(vm).is_ok()
}

/// Where the VM keeps what it knows of its own type of this number: `System.Threading.Tasks.Task` is 46. `None`
/// where no VM was named.
pub fn own_type(number: usize) -> Option<usize> {
  VM.get().map(|vm| vm.types + number * TYPE)
}

/// # Safety
/// The descriptor is the active script's AnimationData type. The VM must capture native stack roots through `call`.
pub(crate) unsafe fn with_animation_object(descriptor: *const u8, data: &AnimationData, call: &mut dyn FnMut(u64)) {
  let Some(vm) = VM.get() else { return };
  let mut root = 0usize;
  // SAFETY: the script's VM is current, with a native stack root established before allocation.
  unsafe { (vm.new_object)(&raw mut root, descriptor as usize) };
  if root == 0 {
    return;
  }
  let payload = data.payload();
  // SAFETY: 0x145369240 of build 1.0.2.1 allocates the descriptor's 144 payload bytes after an eight-byte
  // object header. The verified AnimationData descriptor has no traced fields.
  unsafe { ptr::copy_nonoverlapping(payload.as_ptr(), (root as *mut u8).add(8), payload.len()) };
  call(root as u64);
  // Keep the addressable root on the native stack until the call returns.
  black_box(&root);
}

impl Vm {
  fn table(&self) -> Option<usize> {
    Some(address(self.heap)? + HANDLES)
  }
}

/// An object of the VM that its collector leaves be for as long as this lives. Made and dropped on a script thread
/// of the game, in a tick.
pub struct Held {
  vm: &'static Vm,
  handle: u32,
}

impl Held {
  /// Holds the object at `object`. `None` where no VM was named, or it has no handle left.
  pub fn new(object: usize) -> Option<Self> {
    Self::take(object, HOLDING, 0)
  }

  /// The game's queued field notification uses kind 0 and its shared-slot reference count.
  pub(crate) fn queued_field(object: usize) -> Option<Self> {
    Self::take(object | (1usize << 56), 0, 1)
  }

  fn take(mut object: usize, kind: u32, shared: u32) -> Option<Self> {
    let vm = VM.get()?;
    let table = vm.table()?;
    let block = table + kind as usize * BLOCK;
    let capacity = word(block + CAPACITY)?;
    let prefix = HANDLE | word(table + TABLE_NUMBER)? << 28;
    // SAFETY: the current script heap owns the selected block, and the caller holds this object
    // through the VM dispatcher or an existing root. Field references use the tagged, shared form of 0x141C294F0.
    let index = unsafe { (vm.take_handle)(block, &raw mut object, shared) };
    if index >= capacity {
      return None;
    }
    Some(Self {
      vm,
      handle: prefix | index << 4 | kind,
    })
  }

  pub(crate) fn token(&self) -> u32 {
    self.handle
  }

  /// Where the object is now.
  pub fn at(&self) -> Option<usize> {
    object_at(self.vm.table()?, self.handle)
  }
}

fn object_at(table: usize, handle: u32) -> Option<usize> {
  let kind = handle & 0xF;
  let block = table + kind as usize * BLOCK;
  let index = (handle >> 4) & 0xFFFF;
  if index >= word(block + CAPACITY)? {
    return None;
  }
  let slot = address(block + SLOTS)? + index as usize * word(block + SLOT)? as usize;
  let mut bytes = [0; 8];
  if !memory::read(slot, &mut bytes) {
    return None;
  }
  let object = (u64::from_le_bytes(bytes) & ADDRESS) as usize;
  (object != 0).then_some(object)
}

/// Resolves a live registered provider's holding token under the GC read gate.
/// This borrows the registration's reference. Its lifetime and release remain with the provider.
pub(crate) fn registered_owner(handle: u32) -> Option<usize> {
  let table = VM.get()?.table()?;
  let prefix = HANDLE | word(table + TABLE_NUMBER)? << 28 | HOLDING;
  (handle & !(0xFFFF << 4) == prefix).then_some(())?;
  object_at(table, handle)
}

impl Drop for Held {
  fn drop(&mut self) {
    let Some((table, state)) = self.vm.table().zip(address(self.vm.state)) else {
      return;
    };
    let mut later = [0];
    if !memory::read(state + STATE_LATER, &mut later) {
      return;
    }
    // SAFETY: the handle is one this took of that table and has not given back, and the lock is the heap's own for
    // this, taken and left as the engine does around the same call.
    unsafe {
      (self.vm.lock)(state + STATE_LOCK);
      (self.vm.release_handle)(table, self.handle, u32::from(later[0] & 1));
      (self.vm.unlock)(state + STATE_LOCK);
    }
  }
}

/// A `CancellationTokenSource` of the scripthook's making, held until this goes: an async command given its token
/// ends its task as cancelled once the source is.
pub struct Source {
  held: Held,
  dispose: Handler,
  cancel: Handler,
}

impl Source {
  /// `None` where no VM was named, or it has no handle left.
  pub fn new() -> Option<Self> {
    let vm = VM.get()?;
    let mut object = 0usize;
    // SAFETY: the type is the VM's own, and this is a script thread of the game, where the interpreter makes
    // objects with the same call.
    unsafe { (vm.new_object)(&raw mut object, vm.types + SOURCE * TYPE) };
    if object == 0 {
      return None;
    }
    // Held before anything else is called: nothing refers to the object yet.
    let held = Held::new(object)?;
    // SAFETY: the type's constructor, which takes the new object.
    unsafe { call::call(vm.source_new, &mut [object as u64], &mut []) };
    Some(Self {
      held,
      dispose: vm.source_dispose,
      cancel: vm.source_cancel,
    })
  }

  /// What an async command takes as its token.
  pub fn token(&self) -> Option<u64> {
    self.held.at().map(|at| at as u64)
  }

  pub fn cancel(&self) {
    if let Some(at) = self.held.at() {
      // SAFETY: `Cancel` of the type, on the source this holds.
      unsafe { call::call(self.cancel, &mut [at as u64], &mut []) };
    }
  }
}

impl Drop for Source {
  fn drop(&mut self) {
    if let Some(at) = self.held.at() {
      // SAFETY: `Dispose` of the type, on the source this holds, before it is let go.
      unsafe { call::call(self.dispose, &mut [at as u64], &mut []) };
    }
  }
}
