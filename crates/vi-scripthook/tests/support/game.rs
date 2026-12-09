//! A stand-in for the game as the scripthook's program and thread meet it: its store of programs, the functions
//! that place one, the command that starts a script, and one thread of its pool.
//!
//! `unsafe`: the stand-ins are called through pointers, as the game's functions are.

#![allow(unsafe_code)]

use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};

use parking_lot::{Mutex, MutexGuard};
use vi_core::{
  places::Programs,
  program::{self, Calls},
};
use vi_scripthook::{host::Host, own::Own};

pub const LIBRARY: u32 = 0x4839_1B87;
pub const HANDLE: u32 = 5;
/// The handlers the scripthook's program is built to call, past the image's base.
pub const CALLS: Calls = Calls {
  can_be_paused: 0x03E8_2970,
  each_frame: 0x03DD_F310,
  tick: 0x0B10_0000,
};
const START_NEW_SCRIPT_WITH_NAME_HASH: u64 = 0x5ACC_C56D_14E3_983C;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Call {
  Finish { program: usize },
  AddSlot { number: u32 },
  Slot { handle: u32 },
  AddReference { program: usize },
  Start { program: u64, arguments: u64, entry: u64 },
}

// The game's store of programs and its tables of functions are in its image, and so are these in the test's: an
// address in either is the image's plus 32 bits.
pub static STORE: [AtomicU64; 24] = [const { AtomicU64::new(0) }; 24];
pub static STORE_VTABLE: u8 = 0;
static PROGRAM_VTABLE: u8 = 0;
pub static SLOT: AtomicU64 = AtomicU64::new(0);
/// Where the library is, as the game finds it by its number.
pub static LIBRARY_AT: AtomicUsize = AtomicUsize::new(0);
/// The scripthook's program, once the game holds it.
pub static HELD: AtomicUsize = AtomicUsize::new(0);
/// The one thread of the pool, as much of it as is read: its state at +0x344 and its number at +0x348.
pub static THREAD: [AtomicU64; 0x380 / 8] = [const { AtomicU64::new(0) }; 0x380 / 8];
/// The number the next start gives the thread; zero for a start the game refuses.
pub static NEXT: AtomicU32 = AtomicU32::new(41);
static CALLS_MADE: Mutex<Vec<Call>> = Mutex::new(Vec::new());
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

pub const STATE_AND_NUMBER: usize = 0x340 / 8;
const NUMBER_AND_PRIORITY: usize = 0x348 / 8;

pub fn own_number() -> u32 {
  program::number("vi_scripthook_host")
}

pub fn calls() -> Vec<Call> {
  std::mem::take(&mut CALLS_MADE.lock())
}

fn u64_at(at: usize) -> u64 {
  // SAFETY: the stand-ins are given memory the scripthook made for its program, read within its header.
  unsafe { (at as *const u64).read_unaligned() }
}

unsafe extern "win64" fn by_number(number: u32) -> usize {
  match number {
    LIBRARY => LIBRARY_AT.load(Ordering::Relaxed),
    number if number == own_number() => HELD.load(Ordering::Relaxed),
    _ => 0,
  }
}

unsafe extern "win64" fn finish(program: usize) {
  // The program as the game's own loading leaves one before this step.
  assert_eq!(u64_at(program), &raw const PROGRAM_VTABLE as u64);
  assert_eq!(u64_at(program + 0x08), 0, "no blocks for the game to free");
  assert_eq!(u64_at(program + 0x10) as u32, own_number());
  let rows = u64_at(program + 0x148) as usize;
  assert!(
    (program..program + 0x220).contains(&rows),
    "the rows are in the program's own memory"
  );
  assert_eq!(u64_at(rows + 24 + 8) as u32, LIBRARY);
  assert_eq!(program % 16, 0);
  CALLS_MADE.lock().push(Call::Finish { program });
}

unsafe extern "win64" fn add_slot(store: usize, handle: *mut u32, number: u32) -> *mut u32 {
  assert_eq!(store, STORE.as_ptr() as usize);
  // SAFETY: the scripthook's own place for the handle.
  unsafe { handle.write(HANDLE) };
  CALLS_MADE.lock().push(Call::AddSlot { number });
  handle
}

unsafe extern "win64" fn slot(_store: usize, handle: u32) -> *mut u64 {
  CALLS_MADE.lock().push(Call::Slot { handle });
  SLOT.as_ptr()
}

unsafe extern "win64" fn add_reference(program: usize) {
  assert_eq!(
    SLOT.load(Ordering::Relaxed),
    program as u64,
    "a program is held once it is in its slot"
  );
  HELD.store(program, Ordering::Relaxed);
  CALLS_MADE.lock().push(Call::AddReference { program });
}

unsafe extern "win64" fn thread_by_number(number: u32) -> usize {
  let has = THREAD[NUMBER_AND_PRIORITY].load(Ordering::Relaxed) as u32;
  if number != 0 && has == number {
    THREAD.as_ptr() as usize
  } else {
    0
  }
}

unsafe fn invoke(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  assert_eq!(
    hash, START_NEW_SCRIPT_WITH_NAME_HASH,
    "the one command the scripthook's thread is made with"
  );
  CALLS_MADE.lock().push(Call::Start {
    program: args[0],
    arguments: args[1],
    entry: args[2],
  });
  let number = NEXT.load(Ordering::Relaxed);
  if number != 0 {
    // State 1: started, and not yet run.
    THREAD[STATE_AND_NUMBER].store(1 << 32, Ordering::Relaxed);
    THREAD[NUMBER_AND_PRIORITY].store(u64::from(number), Ordering::Relaxed);
    NEXT.store(number + 1, Ordering::Relaxed);
  }
  ret[0] = u64::from(number);
}

/// The stand-in, which is one for all the tests of a file: they run one at a time, each with the game as it is
/// before the scripthook has done anything in it.
pub struct Game {
  _alone: MutexGuard<'static, ()>,
  image: usize,
  programs: Programs,
}

impl Game {
  pub fn new() -> Self {
    let alone = ONE_AT_A_TIME.lock();
    SLOT.store(0, Ordering::Relaxed);
    HELD.store(0, Ordering::Relaxed);
    NEXT.store(41, Ordering::Relaxed);
    CALLS_MADE.lock().clear();
    for cell in STORE.iter().chain(&THREAD) {
      cell.store(0, Ordering::Relaxed);
    }
    // The store: its table of functions, slots of 0x40 bytes, and a free slot and a free entry.
    STORE[0].store(&raw const STORE_VTABLE as u64, Ordering::Relaxed);
    STORE[0x40 / 8].store(0x40, Ordering::Relaxed);
    STORE[0x58 / 8].store(3, Ordering::Relaxed);
    STORE[0x98 / 8].store(7 << 32, Ordering::Relaxed);
    // Set by whichever test comes first: the invoker is the same for all of them.
    let _ = vi_natives::set_invoker(invoke);

    let places = [
      by_number as *const () as usize,
      finish as *const () as usize,
      add_slot as *const () as usize,
      slot as *const () as usize,
      add_reference as *const () as usize,
      thread_by_number as *const () as usize,
      STORE.as_ptr() as usize,
      &raw const STORE_VTABLE as usize,
      &raw const PROGRAM_VTABLE as usize,
    ];
    let image = places.into_iter().min().expect("nine places");
    let rva = |place: usize| u32::try_from(place - image).expect("the parts of one program are near each other");
    let programs = Programs {
      by_number: rva(places[0]),
      finish: rva(places[1]),
      add_slot: rva(places[2]),
      slot: rva(places[3]),
      add_reference: rva(places[4]),
      thread_by_number: rva(places[5]),
      store: rva(places[6]),
      store_vtable: rva(places[7]),
      program_vtable: rva(places[8]),
    };
    Self {
      _alone: alone,
      image,
      programs,
    }
  }

  /// What puts the scripthook's program into this game.
  pub fn host(&self) -> Host {
    // SAFETY: the stand-ins have the signatures of the game's functions.
    unsafe { Host::new(self.image, self.programs, CALLS) }
  }

  /// The scripthook's thread in this game.
  pub fn own(&self) -> Own {
    // SAFETY: as above.
    unsafe { Own::new(self.image + self.programs.thread_by_number as usize, self.host()) }
  }
}
