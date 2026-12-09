//! The script of the game a tick runs inside, read from the game's memory and never written.
//!
//! An async command makes its task of a type it looks up in the program of the script that calls it, and a script
//! whose program has no such type gets an object without one, which stops the game (seen with
//! `REQUEST_PTFX_ASSET_ASYNC` called while the game was starting, 2026-12-09). So what a script's program can name
//! is asked here first.
//!
//! All of build 1.0.2.1. The game reads the current script as `gs:[0x58]` slot 0, +0x1478 its context, +0x08 the
//! thread, +0x270 the thread's program (0xBCCCD0), and the thread's number at +0x348 (0x192D8E0). A program in
//! memory is laid out as its file is, with the pointers made real: its number at +0x10, its types as a count at
//! +0x2C and an array at +0x30 of 136-byte descriptors sorted by the 64-bit hash of the type's name at +0x10, and
//! the programs it takes types from as a count at +0x144 and an array at +0x148 of 24-byte rows: the program at
//! +0x00 and the first and the end of the indices its types have here at +0x10 and +0x14. The first row is the
//! program itself (0xC275F0, which finds a type by its hash, and 0x5D53770, which finds one by its index).
//!
//! A thread of the game keeps at +0x378 what asks for assets in its name (0xA54D90). A command that loads
//! something calls through it unchecked: `REQUEST_PTFX_ASSET_ASYNC` for an asset not yet loaded stopped the game
//! from a tick inside a thread that had none (2026-12-09).

use std::{collections::HashSet, mem};

use tracing::info;
use vi_process::{memory, tls};

/// `System.Threading.Tasks.Task`1<long>`: the type of the finished task every async command shares.
pub const TASK_OF_LONG: u64 = 0x5FA2_66B6_8FCB_8861;
/// `System.Threading.Tasks.Task`1<RSGS.Core.Ped>`: what the commands that make a ped return.
pub const TASK_OF_PED: u64 = 0x50C4_00F3_3D4A_0D55;

const CONTEXT: usize = 0x1478;
const THREAD: usize = 0x8;
const THREAD_NUMBER: usize = 0x348;
const THREAD_PROGRAM: usize = 0x270;
const THREAD_LOADER: usize = 0x378;

const PROGRAM_NUMBER: usize = 0x10;
const TYPE_COUNT: usize = 0x2C;
const TYPES: usize = 0x30;
const TYPE: usize = 136;
const TYPE_HASH: usize = 0x10;
const IMPORT_COUNT: usize = 0x144;
const IMPORTS: usize = 0x148;
const IMPORT: usize = 24;
const IMPORT_FIRST: usize = 0x10;

/// More than any program has: a count past these is memory that is not a program's.
const MOST_TYPES: u32 = 1 << 20;
const MOST_IMPORTS: u32 = 256;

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

  pub fn number(self) -> Option<u32> {
    read(self.0 + PROGRAM_NUMBER).map(u32::from_le_bytes)
  }

  pub fn type_count(self) -> Option<u32> {
    count(self.0 + TYPE_COUNT, MOST_TYPES)
  }

  /// The programs whose types this one names, itself first, each with the first index its types have here.
  pub fn imports(self) -> Vec<(Program, u32)> {
    let rows = count(self.0 + IMPORT_COUNT, MOST_IMPORTS).zip(address(self.0 + IMPORTS));
    let Some((rows, first)) = rows else { return Vec::new() };
    (0..rows as usize)
      .filter_map(|row| {
        let row = first + row * IMPORT;
        Some((Program(address(row)?), u32::from_le_bytes(read(row + IMPORT_FIRST)?)))
      })
      .collect()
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
}

/// The script a thread of the game is running.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Script {
  pub thread: u32,
  pub program: Program,
  /// Whether the thread has what loads assets in its name: without it, a command that loads something stops the
  /// game.
  pub loads: bool,
}

/// Where the way from a thread to its script ends, with the address the next step was read at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoScript {
  /// The thread has no thread-local storage of the game's.
  Storage,
  Context {
    storage: usize,
  },
  Thread {
    context: usize,
  },
  Program {
    thread: usize,
  },
}

impl Script {
  /// The script of the calling thread, where it is one of the game's and is running one.
  pub fn current() -> Result<Self, NoScript> {
    Self::of(tls::block(0).ok_or(NoScript::Storage)?)
  }

  /// The script of the thread whose thread-local storage of the game is at `storage`.
  pub fn of(storage: usize) -> Result<Self, NoScript> {
    let context = address(storage + CONTEXT).ok_or(NoScript::Context { storage })?;
    let thread = address(context + THREAD).ok_or(NoScript::Thread { context })?;
    let program = address(thread + THREAD_PROGRAM).ok_or(NoScript::Program { thread })?;
    let number = read(thread + THREAD_NUMBER).ok_or(NoScript::Program { thread })?;
    Ok(Self {
      thread: u32::from_le_bytes(number),
      program: Program(program),
      loads: address(thread + THREAD_LOADER).is_some(),
    })
  }
}

/// Tells the log of each script a tick runs inside, once: which it is, whether its thread loads assets, and whether
/// its program can name the tasks' types. Where the script cannot be read, each way of failing is told once.
#[derive(Default)]
pub struct Seen {
  scripts: HashSet<Script>,
  failures: HashSet<mem::Discriminant<NoScript>>,
}

impl Seen {
  pub fn note(&mut self, script: Result<Script, NoScript>) {
    match script {
      Ok(script) if self.scripts.insert(script) => told(script),
      Err(failure) if self.failures.insert(mem::discriminant(&failure)) => {
        info!(failure = ?failure, storage = ?tls::block(0), "a tick whose script cannot be read");
      }
      _ => {}
    }
  }
}

fn told(script: Script) {
  let imports = script.program.imports();
  let numbers: Vec<String> = imports
    .iter()
    .map(|(program, first)| format!("{:08X}@{first}", program.number().unwrap_or_default()))
    .collect();
  info!(
    thread = script.thread,
    loads = script.loads,
    program = format_args!("{:08X}", script.program.number().unwrap_or_default()),
    types = ?script.program.type_count(),
    imports = %numbers.join(" "),
    task_of_long = ?script.program.type_index(TASK_OF_LONG),
    task_of_ped = ?script.program.type_index(TASK_OF_PED),
    "a tick inside this script"
  );
}
