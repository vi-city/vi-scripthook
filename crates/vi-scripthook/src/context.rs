//! The game's script threads and their programs, read from the game's memory and never written.
//!
//! An async command makes its task of a type it looks up in the program of the script that calls it, and a script
//! whose program has no such type gets an object without one, which stops the game (seen with
//! `REQUEST_PTFX_ASSET_ASYNC` called while the game was starting, 2026-12-09). So what a script's program can name
//! is asked here first.
//!
//! All of build 1.0.2.1. The VM passes the context a script runs in to the function its calls of the methods of
//! its own types go through, as the first argument (0x3DE1F10 and the interpreter, 0x3DE2550). At +0x08 of a context is
//! its thread; of a thread, the program at +0x270, the state at +0x344, the number at +0x348 and the priority at +0x34C
//! (0x1C18340, which gives a thread its program). A program in memory is laid out as its file is, with the
//! pointers made real: its number at +0x10, its types as a count at +0x2C and an array at +0x30 of 136-byte
//! descriptors sorted by the 64-bit hash of the type's name at +0x10, and the programs it takes types from as a
//! count at +0x144 and an array at +0x148 of 24-byte rows: the program at +0x00 and the first and the end of the
//! indices its types have here at +0x10 and +0x14. The first row is the program itself (0xC275F0, which finds a
//! type by its hash, and 0x5D53770, which finds one by its index).
//!
//! A type's descriptor has at +0x08 what the collector needs of an object of the type: a word whose low three bits
//! are 5, with a bit from the twelfth on for each cell of the object past its header that is a reference. At +0x20
//! is the type it extends, in memory the address of that type's descriptor (seen in the game, 2026-12-09: the
//! `Task<Ped>` of the core library has the VM's own `Task` there, and 0x3025 at +0x08). A task's result is the
//! third of those cells, after the two of every task.
//!
//! A thread of the game's pool keeps at +0x378 what asks for assets in its name, which holds the thread's number at
//! +0x1C (0x19F9370 makes one and writes it there). A command that loads something calls through it unchecked
//! (0xA54D90): `REQUEST_PTFX_ASSET_ASYNC` for an asset not yet loaded stopped the game from a tick inside a thread
//! that had none (2026-12-09). The threads the game makes for its other threads to run scripts on keep a small
//! number at +0x378 instead (0x66170).

use vi_core::program::Library;
use vi_process::memory;

const CONTEXT_THREAD: usize = 0x8;

const THREAD_PROGRAM: usize = 0x270;
const THREAD_STATE: usize = 0x344;
const THREAD_NUMBER: usize = 0x348;
const THREAD_PRIORITY: usize = 0x34C;
const THREAD_LOADER: usize = 0x378;
const LOADER_THREAD: usize = 0x1C;

const PROGRAM_NUMBER: usize = 0x10;
const TYPE_COUNT: usize = 0x2C;
const TYPES: usize = 0x30;
const TYPE: usize = 136;
const TYPE_HASH: usize = 0x10;
const TYPE_COLLECTED: usize = 0x08;
const TYPE_EXTENDS: usize = 0x20;
const COLLECTED_BY_CELL: u64 = 5;
const FIRST_CELL_BIT: u32 = 12;
const RESULT_CELL: u32 = 2;
const IMPORT_COUNT: usize = 0x144;
const IMPORTS: usize = 0x148;
const IMPORT: usize = 24;
const IMPORT_GLOBALS: usize = 0xC;
const IMPORT_FIRST: usize = 0x10;
const IMPORT_END: usize = 0x14;
const POOL: usize = 0xF0;
const FLAGS: usize = 0x110;
const GLOBALS_HAVE_BITMAP: u32 = 2;
const LAYOUT: usize = 0x114;
const OWN_GLOBALS: usize = 0x11C;
const GLOBALS_ALIGN: usize = 0x120;
const GLOBALS_BITMAP: usize = 0x124;
const SETUP_ORDER: usize = 0x130;
const CELL: u32 = 8;

/// More than any program has: a count past these is memory that is not a program's.
const MOST_TYPES: u32 = 1 << 20;
const MOST_IMPORTS: u32 = 256;
const MOST_GLOBALS: u32 = 1 << 24;

fn read<const N: usize>(at: usize) -> Option<[u8; N]> {
  let mut bytes = [0; N];
  memory::read(at, &mut bytes).then_some(bytes)
}

fn address(at: usize) -> Option<usize> {
  read(at).map(usize::from_le_bytes).filter(|address| *address != 0)
}

fn count(at: usize, most: u32) -> Option<u32> {
  read(at).map(u32::from_le_bytes).filter(|count| *count <= most)
}

/// A script program of the game, by where it is in memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Program(usize);

impl Program {
  pub fn at(address: usize) -> Self {
    Self(address)
  }

  pub fn address(self) -> usize {
    self.0
  }

  pub fn number(self) -> Option<u32> {
    read(self.0 + PROGRAM_NUMBER).map(u32::from_le_bytes)
  }

  pub fn type_count(self) -> Option<u32> {
    count(self.0 + TYPE_COUNT, MOST_TYPES)
  }

  /// The rows of the programs whose types this one names, itself first: the program, and where the row is.
  fn rows(self) -> Vec<(Program, usize)> {
    let rows = count(self.0 + IMPORT_COUNT, MOST_IMPORTS).zip(address(self.0 + IMPORTS));
    let Some((rows, first)) = rows else { return Vec::new() };
    (0..rows as usize)
      .filter_map(|row| {
        let row = first + row * IMPORT;
        Some((Program(address(row)?), row))
      })
      .collect()
  }

  /// The programs whose types this one names, itself first, each with the first index its types have here.
  pub fn imports(self) -> Vec<(Program, u32)> {
    let first = |row: usize| read(row + IMPORT_FIRST).map(u32::from_le_bytes);
    self
      .rows()
      .into_iter()
      .filter_map(|(program, row)| Some((program, first(row)?)))
      .collect()
  }

  /// What a program that takes the types of the program numbered `number` writes down of it, read here: from a
  /// program that takes them itself and has a thread, so that its header says which cells of a thread's globals
  /// hold references (a bit a cell, in its constant pool at the offset +0x124 gives; build 1.0.2.1, 0x2099620).
  /// `None` where this program does not take from that one, or has no such bits.
  pub fn library(self, number: u32) -> Option<Library> {
    let (library, row) = self
      .rows()
      .into_iter()
      .skip(1)
      .find(|(program, _)| program.number() == Some(number))?;
    let word = |at: usize| read(at).map(u32::from_le_bytes);
    let globals = word(library.0 + OWN_GLOBALS).filter(|bytes| *bytes <= MOST_GLOBALS)?;
    // Only a program threads are started on has the bits: one with the order its libraries are set up in.
    if word(self.0 + FLAGS)? & GLOBALS_HAVE_BITMAP == 0 || word(self.0 + SETUP_ORDER)? == u32::MAX {
      return None;
    }
    let bitmap = address(self.0 + POOL)? + word(self.0 + GLOBALS_BITMAP)? as usize;
    let first = (word(row + IMPORT_GLOBALS)? / CELL) as usize;
    let cells = (globals / CELL) as usize;
    let mut references = vec![0u64; cells.div_ceil(64)];
    for cell in 0..cells {
      let from = first + cell;
      let bits = u64::from_le_bytes(read(bitmap + from / 64 * 8)?);
      references[cell / 64] |= (bits >> (from % 64) & 1) << (cell % 64);
    }
    Some(Library {
      number,
      layout: word(library.0 + LAYOUT)?,
      types: library.type_count()?,
      globals,
      globals_align: word(library.0 + GLOBALS_ALIGN)?,
      references,
    })
  }

  /// Where among this program's own types the one of this name is: they are sorted by the hash.
  fn own_type(self, hash: u64) -> Option<u32> {
    let types = address(self.0 + TYPES)?;
    let hash_of = |index: u32| read(types + index as usize * TYPE + TYPE_HASH).map(u64::from_le_bytes);
    let (mut low, mut high) = (0, self.type_count()?);
    while low < high {
      let middle = low + (high - low) / 2;
      match hash_of(middle)?.cmp(&hash) {
        std::cmp::Ordering::Less => low = middle + 1,
        std::cmp::Ordering::Greater => high = middle,
        std::cmp::Ordering::Equal => return Some(middle),
      }
    }
    None
  }

  /// The index a script of this program names the type by: what an async command takes as its task's type. `None`
  /// where neither the program nor one it takes types from has the type.
  pub fn type_index(self, hash: u64) -> Option<u32> {
    self
      .imports()
      .into_iter()
      .find_map(|(program, first)| Some(first + program.own_type(hash)?))
  }

  /// Where the type a script of this program names by `index` is described. `None` for an index that names none.
  pub fn type_at(self, index: u32) -> Option<usize> {
    let word = |at: usize| read(at).map(u32::from_le_bytes);
    self.rows().into_iter().find_map(|(program, row)| {
      let (first, end) = (word(row + IMPORT_FIRST)?, word(row + IMPORT_END)?);
      let place = index.checked_sub(first).filter(|_| index < end)?;
      if place >= program.type_count()? {
        return None;
      }
      Some(address(program.0 + TYPES)? + place as usize * TYPE)
    })
  }

  /// Whether the result of a task of the type named by `index` is a reference, which the collector follows.
  /// `None` where the index names no type, or one that does not extend the type described at `task`: the VM's own
  /// `Task`.
  pub fn task_type(self, index: u32, task: usize) -> Option<bool> {
    let described = self.type_at(index)?;
    if address(described + TYPE_EXTENDS)? != task {
      return None;
    }
    let collected = read(described + TYPE_COLLECTED).map(u64::from_le_bytes)?;
    (collected & 7 == COLLECTED_BY_CELL).then_some(collected >> (FIRST_CELL_BIT + RESULT_CELL) & 1 == 1)
  }
}

/// A script thread of the game, by where it is in memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Thread(usize);

impl Thread {
  pub fn at(address: usize) -> Self {
    Self(address)
  }

  pub fn address(self) -> usize {
    self.0
  }

  /// Zero for a thread of the pool that runs nothing.
  pub fn number(self) -> Option<u32> {
    read(self.0 + THREAD_NUMBER).map(u32::from_le_bytes)
  }

  /// 1 started and not yet run, 2 between its runs, 3 running, 4 to 7 ending and ended.
  pub fn state(self) -> Option<u8> {
    read(self.0 + THREAD_STATE).map(u8::from_le_bytes)
  }

  pub fn priority(self) -> Option<u32> {
    read(self.0 + THREAD_PRIORITY).map(u32::from_le_bytes)
  }

  pub fn program(self) -> Option<Program> {
    address(self.0 + THREAD_PROGRAM).map(Program)
  }

  /// Whether the thread has what loads assets in its name: without it, a command that loads something stops the
  /// game. Only the threads of the game's pool have it.
  pub fn loads(self) -> bool {
    let of_loader = address(self.0 + THREAD_LOADER)
      .and_then(|loader| read(loader + LOADER_THREAD))
      .map(u32::from_le_bytes);
    of_loader.is_some_and(|number| number != 0 && Some(number) == self.number())
  }
}

/// The script a thread of the game is running.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Script {
  pub thread: u32,
  pub program: Program,
  pub loads: bool,
}

/// Where the way from a context to its script ends, with the address the next step was read at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoScript {
  Thread { context: usize },
  Program { thread: usize },
}

impl Script {
  /// The script that runs in the VM's context at `context`.
  pub fn of(context: usize) -> Result<Self, NoScript> {
    let thread = address(context + CONTEXT_THREAD).ok_or(NoScript::Thread { context })?;
    let no_program = NoScript::Program { thread };
    let thread = Thread(thread);
    Ok(Self {
      thread: thread.number().ok_or(no_program)?,
      program: thread.program().ok_or(no_program)?,
      loads: thread.loads(),
    })
  }
}
