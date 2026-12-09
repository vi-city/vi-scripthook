//! The scripthook's own script program, put into the game: one whose thread calls the scripthook once a frame and
//! does nothing else (`vi_core::program`), so that the scripthook's thread runs no script of the game's.
//!
//! The game loads its programs from its archives; this one it is handed in memory, as its own loading would leave
//! it. All of build 1.0.2.1, read in IDA (vi-decompiler, `.tmp/authoring/LOADING.md`): the file's pointers are
//! made real and the program's table of functions set, the game finishes the placing (it finds the library the
//! program takes its types from, which must be loaded, and becomes one more holder of it), a slot of the game's
//! store of programs is taken for the program's number, the program's address is written into the slot, and the
//! scripthook becomes a holder of the program. The game destroys a program when its last holder lets go, freeing
//! every part of it as memory of its own; this one's is not, so the scripthook never lets go.
//!
//! What is written of the game's memory: the eight bytes of the slot. The rest the game's functions write.
//!
//! `unsafe`: the game's functions are called through pointers, and the slot is written.

#![allow(unsafe_code)]

use std::mem;

use tracing::info;
use vi_core::{
  places::Programs,
  program::{self, Calls},
};
use vi_process::memory;

use crate::context::{Program, Script};

const NAME: &str = "vi_scripthook_host";
/// The program every script of the game takes the tasks' types from.
const LIBRARY: u32 = 0x4839_1B87;

/// Of the store: how large a slot is, the next free slot in the low half and "none" for it, and the next free
/// entry of the map from a number to its slot with "none" for that. Taking a slot stops the game where either is
/// out (0x2994200, 0x55AA720).
const SLOT_SIZE: usize = 0x40;
const SMALLEST_SLOT: u32 = 0x38;
const FREE_SLOT: usize = 0x58;
const NO_SLOT: u32 = 0xFFFF_FFFE;
const FREE_ENTRY: usize = 0x9C;
const NO_ENTRY: u32 = u32::MAX;

type ByNumber = unsafe extern "win64" fn(u32) -> usize;
type Finish = unsafe extern "win64" fn(usize);
type AddSlot = unsafe extern "win64" fn(usize, *mut u32, u32) -> *mut u32;
type Slot = unsafe extern "win64" fn(usize, u32) -> *mut u64;
type AddReference = unsafe extern "win64" fn(usize);

/// Why the program is not in the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotLoaded {
  /// The script the tick is inside does not take from the library, or its program does not say which of the
  /// library's globals hold references.
  NoLibraryAround,
  /// The library the script names is not the one the game finds by its number.
  LibraryNotLoaded,
  /// The store is not what this build's is: what its first eight bytes are.
  NotTheStore { vtable: Option<usize> },
  /// The store has no slot or no entry left.
  StoreFull,
  /// The game gave no slot.
  NoSlot,
  /// The game does not find the program by its number once it is in.
  NotFound,
  /// An earlier try got as far as the game's own steps and failed there: another would repeat them.
  Abandoned,
}

pub struct Host {
  by_number: ByNumber,
  finish: Finish,
  add_slot: AddSlot,
  slot: Slot,
  add_reference: AddReference,
  store: usize,
  store_vtable: usize,
  program_vtable: usize,
  calls: Calls,
  abandoned: bool,
}

fn word(at: usize) -> Option<u32> {
  let mut bytes = [0; 4];
  memory::read(at, &mut bytes).then(|| u32::from_le_bytes(bytes))
}

fn address(at: usize) -> Option<usize> {
  let mut bytes = [0; 8];
  memory::read(at, &mut bytes).then(|| usize::from_le_bytes(bytes))
}

impl Host {
  /// # Safety
  ///
  /// `programs` must be where those functions and tables are in the game's image at `image`, and `calls` where
  /// the handlers the program calls are past that image's base.
  pub unsafe fn new(image: usize, programs: Programs, calls: Calls) -> Self {
    let at = |rva: u32| image + rva as usize;
    // SAFETY: the caller vouches that these are the functions, which have these signatures.
    unsafe {
      Self {
        by_number: mem::transmute::<usize, ByNumber>(at(programs.by_number)),
        finish: mem::transmute::<usize, Finish>(at(programs.finish)),
        add_slot: mem::transmute::<usize, AddSlot>(at(programs.add_slot)),
        slot: mem::transmute::<usize, Slot>(at(programs.slot)),
        add_reference: mem::transmute::<usize, AddReference>(at(programs.add_reference)),
        store: at(programs.store),
        store_vtable: at(programs.store_vtable),
        program_vtable: at(programs.program_vtable),
        calls,
        abandoned: false,
      }
    }
  }

  /// The number of the scripthook's program, once the game has it: put there now where it is not. `around` is the
  /// script the tick runs inside, whose program tells what the library is like. Called in a tick, on a script
  /// thread of the game.
  pub fn load(&mut self, around: Script) -> Result<u32, NotLoaded> {
    let number = program::number(NAME);
    // SAFETY: the game's own function, which takes any number.
    if unsafe { (self.by_number)(number) } != 0 {
      return Ok(number);
    }
    if self.abandoned {
      return Err(NotLoaded::Abandoned);
    }
    let library = around.program.library(LIBRARY).ok_or(NotLoaded::NoLibraryAround)?;
    let named = around
      .program
      .imports()
      .into_iter()
      .map(|(program, _)| program)
      .find(|program| program.number() == Some(LIBRARY));
    // SAFETY: as above.
    let found = unsafe { (self.by_number)(LIBRARY) };
    if found == 0 || named.map(Program::address) != Some(found) {
      return Err(NotLoaded::LibraryNotLoaded);
    }
    self.check_store()?;

    let file = program::host(NAME, &library, self.calls);
    // Never freed: the game keeps the program's address for as long as it runs. Aligned to 16 bytes, as the game's
    // own are.
    let memory: &'static mut [u128] = Box::leak(vec![0u128; file.len() / 16].into_boxed_slice());
    let at = memory.as_ptr() as usize;
    let placed = program::placed(file, at as u64, self.program_vtable as u64);
    for (cell, bytes) in memory.iter_mut().zip(placed.chunks_exact(16)) {
      *cell = u128::from_le_bytes(bytes.try_into().expect("sixteen bytes"));
    }

    // From here on the game has been changed: a failure is not tried again.
    self.abandoned = true;
    let mut handle = 0u32;
    // SAFETY: the program is laid out as the game's own loading leaves one before this step, with the library it
    // takes from loaded; the store is this build's, with a slot and an entry free; and this is a script thread of
    // the game, where the game itself starts scripts.
    let slot = unsafe {
      (self.finish)(at);
      (self.add_slot)(self.store, &raw mut handle, number);
      (self.slot)(self.store, handle)
    };
    if slot.is_null() {
      return Err(NotLoaded::NoSlot);
    }
    // SAFETY: the slot is the one just taken, whose first eight bytes are the address of its program; the game's
    // own loading writes them the same way. The program must be in its slot before it is held.
    unsafe {
      slot.write(at as u64);
      (self.add_reference)(at);
    }
    // SAFETY: as above.
    if unsafe { (self.by_number)(number) } != at {
      return Err(NotLoaded::NotFound);
    }
    info!(
      program = format_args!("{number:08X}"),
      at = format_args!("{at:#X}"),
      library_types = library.types,
      library_globals = library.globals,
      "the scripthook's own script program is in the game"
    );
    Ok(number)
  }

  fn check_store(&self) -> Result<(), NotLoaded> {
    let vtable = address(self.store);
    if vtable != Some(self.store_vtable) {
      return Err(NotLoaded::NotTheStore { vtable });
    }
    let room = word(self.store + SLOT_SIZE).is_some_and(|size| size >= SMALLEST_SLOT)
      && word(self.store + FREE_SLOT).is_some_and(|next| next != NO_SLOT)
      && word(self.store + FREE_ENTRY).is_some_and(|next| next != NO_ENTRY);
    if room { Ok(()) } else { Err(NotLoaded::StoreFull) }
  }
}
