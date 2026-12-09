//! A stand-in for the game's script VM, as much of it as `managed` calls and reads: the heap's table of handles,
//! and the functions that make an object, take and give back a handle, and are a source's methods.
//!
//! `unsafe`: `managed` calls the game's functions through pointers, here those of the stand-in.

#![allow(unsafe_code)]

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use parking_lot::{Mutex, MutexGuard};
use vi_core::{builds::Managed, call::CallContext};
use vi_scripthook::managed;

pub const SLOTS: usize = 4;
const TABLE: usize = 0x1588 / 8;
pub const TABLE_NUMBER: u32 = 3;
/// The kind of handle that holds its object: its block is the table's third, 64 bytes each.
pub const HOLDING: usize = 2;
const BLOCK: usize = TABLE + HOLDING * 0x40 / 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Call {
  NewObject { of: usize },
  Take { object: usize },
  Lock(usize),
  Release { handle: u32, later: u32 },
  Unlock(usize),
  Construct(u64),
  Cancel(u64),
  Dispose(u64),
}

// The VM's heaps and types are in the game's image, and so are these in the test's.
static HEAPS: [AtomicUsize; 4] = [const { AtomicUsize::new(0) }; 4];
static STATES: [AtomicUsize; 4] = [const { AtomicUsize::new(0) }; 4];
/// The scripts' heap, as much of it as is read: its table of handles at +0x1588.
pub static HEAP: [AtomicU64; 0x1800 / 8] = [const { AtomicU64::new(0) }; 0x1800 / 8];
pub static STATE: [AtomicU64; 0x20] = [const { AtomicU64::new(0) }; 0x20];
pub static HANDLE_SLOTS: [AtomicU64; SLOTS] = [const { AtomicU64::new(0) }; SLOTS];
pub static TYPES: u8 = 0;
/// The object the VM makes next.
pub static NEW: AtomicUsize = AtomicUsize::new(0);
static CALLS: Mutex<Vec<Call>> = Mutex::new(Vec::new());
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

pub fn calls() -> Vec<Call> {
  std::mem::take(&mut CALLS.lock())
}

unsafe extern "win64" fn new_object(out: *mut usize, of: usize) {
  CALLS.lock().push(Call::NewObject { of });
  // SAFETY: the scripthook's own place for the object's address.
  unsafe { out.write(NEW.load(Ordering::Relaxed)) };
}

unsafe extern "win64" fn take_handle(block: usize, object: *mut usize, _same: u32) -> u32 {
  assert_eq!(block, HEAP.as_ptr() as usize + 0x1588 + HOLDING * 0x40);
  // SAFETY: the scripthook's own copy of the object's address.
  let object = unsafe { object.read() };
  CALLS.lock().push(Call::Take { object });
  let free = HANDLE_SLOTS.iter().position(|slot| slot.load(Ordering::Relaxed) == 0);
  match free {
    Some(index) => {
      // The address in the low 56 bits, and a count of holders above them.
      HANDLE_SLOTS[index].store(object as u64 | 1 << 56, Ordering::Relaxed);
      index as u32
    }
    None => SLOTS as u32,
  }
}

unsafe extern "win64" fn release_handle(table: usize, handle: u32, later: u32) {
  assert_eq!(table, HEAP.as_ptr() as usize + 0x1588);
  CALLS.lock().push(Call::Release { handle, later });
  assert_eq!(
    handle as usize & 0xF,
    HOLDING,
    "the block is the one of the handle's kind"
  );
  HANDLE_SLOTS[(handle >> 4 & 0xFFFF) as usize].store(0, Ordering::Relaxed);
}

unsafe extern "win64" fn lock(lock: usize) {
  CALLS.lock().push(Call::Lock(lock));
}

unsafe extern "win64" fn unlock(lock: usize) {
  CALLS.lock().push(Call::Unlock(lock));
}

fn this(context: *mut CallContext) -> u64 {
  // SAFETY: the scripthook calls a method with the object as its one cell.
  unsafe { (*context).args.read() }
}

unsafe extern "win64" fn construct(context: *mut CallContext) {
  CALLS.lock().push(Call::Construct(this(context)));
}

unsafe extern "win64" fn cancel(context: *mut CallContext) {
  CALLS.lock().push(Call::Cancel(this(context)));
}

unsafe extern "win64" fn dispose(context: *mut CallContext) {
  CALLS.lock().push(Call::Dispose(this(context)));
}

/// The stand-in as a VM that holds nothing, which is one for all the tests: they run one at a time.
pub fn vm() -> MutexGuard<'static, ()> {
  let alone = ONE_AT_A_TIME.lock();
  for slot in &HANDLE_SLOTS {
    slot.store(0, Ordering::Relaxed);
  }
  HEAPS[2].store(HEAP.as_ptr() as usize, Ordering::Relaxed);
  STATES[2].store(STATE.as_ptr() as usize, Ordering::Relaxed);
  // The table's block of handles that hold: where its slots are, how many, eight bytes each. And the table's own
  // number.
  HEAP[BLOCK + 1].store(HANDLE_SLOTS.as_ptr() as u64, Ordering::Relaxed);
  HEAP[BLOCK + 2].store(SLOTS as u64 | 8 << 32, Ordering::Relaxed);
  HEAP[TABLE + 0x248 / 8].store(u64::from(TABLE_NUMBER), Ordering::Relaxed);
  // A handle is given back at once: the byte at +0x81 of the heap's state is clear.
  STATE[0x80 / 8].store(0, Ordering::Relaxed);

  let places = [
    new_object as *const () as usize,
    take_handle as *const () as usize,
    release_handle as *const () as usize,
    lock as *const () as usize,
    unlock as *const () as usize,
    HEAPS.as_ptr() as usize,
    STATES.as_ptr() as usize,
    &raw const TYPES as usize,
    construct as *const () as usize,
    cancel as *const () as usize,
    dispose as *const () as usize,
  ];
  let image = places.into_iter().min().expect("eleven places");
  let rva = |place: usize| u32::try_from(place - image).expect("the parts of one program are near each other");
  let managed = Managed {
    new_object: rva(places[0]),
    take_handle: rva(places[1]),
    release_handle: rva(places[2]),
    lock: rva(places[3]),
    unlock: rva(places[4]),
    heaps: rva(places[5]),
    heap_states: rva(places[6]),
    builtin_types: rva(places[7]),
    source_new: rva(places[8]),
    source_cancel: rva(places[9]),
    source_dispose: rva(places[10]),
  };
  // SAFETY: the stand-ins have the signatures of the game's functions. Named by whichever test comes first.
  let _ = unsafe { managed::set(image, managed) };
  CALLS.lock().clear();
  alone
}

/// The handle of the slot `index`: the table's number in the top bits, under the highest, and its kind in the
/// lowest.
pub fn handle(index: u32) -> u32 {
  0x8000_0000 | TABLE_NUMBER << 28 | index << 4 | HOLDING as u32
}

pub fn given_back(index: u32, later: u32) -> [Call; 3] {
  let lock = STATE.as_ptr() as usize + 0x88;
  [
    Call::Lock(lock),
    Call::Release {
      handle: handle(index),
      later,
    },
    Call::Unlock(lock),
  ]
}
