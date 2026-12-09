//! A script program of the scripthook's own, as the game keeps one in a file (`.t59`, VM version 0x6F): one whose
//! thread calls the scripthook once a frame, and does nothing else.
//!
//! All of build 1.0.2.1, read in IDA and checked on the 746 programs of the game's script archives (vi-decompiler,
//! `.tmp/authoring`). A program is 0x180 bytes of header and what the header points at, a pointer being
//! 0x5000_0000 plus an offset into the file until the game places the program (0x3E091C0, then 0x3E09470). The
//! game's store of programs, the rows of what a program takes from another, and
//! `START_NEW_SCRIPT_WITH_NAME_HASH` all know a program by its number, the Jenkins hash of its name in lower case.
//!
//! A thread is started on an entry of a program, found by the hash of its name among the program's exports, and
//! the start is refused unless the entry takes as many values as are passed (0x3DEBBD0): this program has one
//! entry, of the name hash 0, which takes none.
//!
//! A thread lives for as long as it has a function to be called with each frame: its scheduler calls that
//! function, and ends the thread once a call leaves it without one (0x3DE1000). A script names the function with
//! the command 0x0DBE8AFEE93E1FA1, which takes a delegate. No script of the game does so itself: all leave it to
//! the framework they share. This program's entry does, as that framework does, with a delegate of the program's
//! other function, which calls the scripthook.
//!
//! While the game is paused its scheduler calls with their function only the threads that are not to be paused
//! (0x29D1780: a thread's byte at +0x39E, which `SET_THIS_SCRIPT_CAN_BE_PAUSED` writes, 0x3EB9470). The entry says
//! first that this thread is not, as the game's `StorePage` does.
//!
//! A program calls a command by where its handler is past the image's base, in 32 bits, and the interpreter calls
//! the handler there itself (0x3DE7411; in the game's `StorePage`, `CALL_NATIVE 0x3E82970 1 0` is
//! `SET_THIS_SCRIPT_CAN_BE_PAUSED`). So the scripthook's own function is called the same way, through a jump
//! placed within those 32 bits (`jump`).
//!
//! The code is kept encoded: an opcode is the 16 bits that times 0x3315 give it, and the byte `i` of its operands
//! is masked and times 0x6D (the interpreter's loop, 0x3DE2550).

const HEADER: usize = 0x180;
/// What a pointer into the file is before the game places the program.
const IN_FILE: u64 = 0x5000_0000;
const VERSION: [u32; 3] = [0x6F, 0xEADB_CE67, 0x5936_CAB2];
/// A started thread takes the image's base from the first program started: this, turned and mixed with the
/// program's number, is at +0x24 (0x1C18340).
const BASE_KEY: u32 = 0x01D1_09B0;
/// The header's flags as 744 of the game's programs have them, less the bit that says the globals have a bitmap.
const FLAGS: u32 = 0x190;
const GLOBALS_BITMAP: u32 = 2;
const NONE: u32 = u32::MAX;
const CELL: u32 = 8;

const OPCODE_FACTOR: u16 = 0x3315;
const OPERAND_FACTOR: u8 = 0x6D;
const OPERAND_MASK: [u8; 16] = [
  0x85, 0x94, 0xA7, 0xB6, 0xC1, 0xD0, 0xE3, 0xF2, 0x0D, 0x1C, 0x2F, 0x3E, 0x49, 0x58, 0x6B, 0x7A,
];
/// The opcodes, as the game's own programs use them: a function that takes nothing and keeps nothing starts
/// without an `ENTER` (`DefaultGameMode`'s entry), and a delegate is made of its target, here none, and its
/// function, pushed in that order (`ActivityPoint`'s entry).
const PUSH_0: u16 = 0x021;
/// The row of the program the function is in, 0 for this one, and where in its code the function is.
const LOAD_FUNCTION: u16 = 0x07E;
/// The method that makes the object, and the VM's own type of it.
const NEW_BUILTIN_OBJECT: u16 = 0x16F;
const MAKE: u8 = 0;
const DELEGATE: u8 = 2;
/// Where the handler is past the image's base, how many cells it takes, and how many it returns.
const CALL_NATIVE: u16 = 0x08B;
/// `LEAVE` with nothing returned.
const LEAVE: u16 = 0x090;

/// Where the header keeps its pointers into the file: the map of its blocks, the code, the constant pool, the
/// exports and the rows of what it takes from others.
pub const POINTERS: [usize; 5] = [BLOCKS, 0xE8, 0xF0, 0x100, 0x148];
const BLOCKS: usize = 0x08;

/// The program another takes its types from, as much of it as the one that takes them writes down.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Library {
  pub number: u32,
  /// The word at +0x114 of its header, which those that take from it repeat.
  pub layout: u32,
  pub types: u32,
  /// The bytes of its own globals in a thread, and how they are aligned.
  pub globals: u32,
  pub globals_align: u32,
  /// A bit per cell of those globals, set where the cell holds a reference.
  pub references: Vec<u64>,
}

/// The handlers the program calls, by where each is past the image's base.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Calls {
  /// `SET_THIS_SCRIPT_CAN_BE_PAUSED`, which takes whether.
  pub can_be_paused: u32,
  /// The command that names the function a thread is called with each frame: it takes a delegate.
  pub each_frame: u32,
  /// What that function calls: it takes nothing and returns nothing.
  pub tick: u32,
}

/// Machine code that goes on at `to` from wherever it is: `mov rax, to` and `jmp rax`. Placed within 32 bits past
/// the image's base, it stands there for a handler that is not.
pub fn jump(to: u64) -> [u8; 12] {
  let mut code = [0x48, 0xB8, 0, 0, 0, 0, 0, 0, 0, 0, 0xFF, 0xE0];
  code[2..10].copy_from_slice(&to.to_le_bytes());
  code
}

/// The number of the program of this name.
pub fn number(name: &str) -> u32 {
  let mut hash = 0u32;
  for byte in name.bytes() {
    hash = hash.wrapping_add(u32::from(byte.to_ascii_lowercase()));
    hash = hash.wrapping_add(hash << 10);
    hash ^= hash >> 6;
  }
  hash = hash.wrapping_add(hash << 3);
  hash ^= hash >> 11;
  hash.wrapping_add(hash << 15)
}

/// The number that undoes a multiplication by the odd `factor`, modulo 2^16.
const fn undo(factor: u16) -> u16 {
  let mut inverse = factor;
  let mut round = 0;
  while round < 4 {
    inverse = inverse.wrapping_mul(2u16.wrapping_sub(factor.wrapping_mul(inverse)));
    round += 1;
  }
  inverse
}

fn encode(code: &mut Vec<u8>, opcode: u16, operands: &[u8]) {
  code.extend(opcode.wrapping_mul(undo(OPCODE_FACTOR)).to_le_bytes());
  let unmultiply = undo(u16::from(OPERAND_FACTOR)).to_le_bytes()[0];
  code.extend(
    operands
      .iter()
      .zip(OPERAND_MASK)
      .map(|(byte, mask)| byte.wrapping_mul(unmultiply) ^ mask),
  );
}

struct File(Vec<u8>);

impl File {
  /// Appends `part` at a multiple of 16 bytes, and returns where.
  fn place(&mut self, part: &[u8]) -> usize {
    self.0.resize(self.0.len().next_multiple_of(16), 0);
    let at = self.0.len();
    self.0.extend(part);
    at
  }

  fn u32(&mut self, at: usize, value: u32) {
    self.0[at..at + 4].copy_from_slice(&value.to_le_bytes());
  }

  fn pointer(&mut self, at: usize, to: usize) {
    self.0[at..at + 8].copy_from_slice(&(IN_FILE + to as u64).to_le_bytes());
  }
}

/// The program's code: its entry, which has the thread called with the other function each frame, and that
/// function, which calls the scripthook.
fn code(calls: Calls) -> Vec<u8> {
  let call = |handler: u32, takes: u8| {
    let mut operands = handler.to_le_bytes().to_vec();
    operands.extend([takes, 0]);
    operands
  };
  let mut each_frame = Vec::new();
  encode(&mut each_frame, CALL_NATIVE, &call(calls.tick, 0));
  encode(&mut each_frame, LEAVE, &[]);

  // The entry is the same length wherever the other function is, which is right after it.
  let entry = |function: u32| {
    let mut code = Vec::new();
    // Not to be paused, so that the thread is called while the game is.
    encode(&mut code, PUSH_0, &[]);
    encode(&mut code, CALL_NATIVE, &call(calls.can_be_paused, 1));
    encode(&mut code, PUSH_0, &[]);
    let mut operands = vec![0];
    operands.extend(function.to_le_bytes());
    encode(&mut code, LOAD_FUNCTION, &operands);
    encode(&mut code, NEW_BUILTIN_OBJECT, &[MAKE, DELEGATE]);
    encode(&mut code, CALL_NATIVE, &call(calls.each_frame, 1));
    encode(&mut code, LEAVE, &[]);
    code
  };
  let mut code = entry(entry(0).len() as u32);
  code.extend(each_frame);
  code
}

/// The file of a program of this name that takes the types of `library`, which itself takes from none, and has
/// one entry: of the name hash 0, with no parameters, after which its thread calls `calls.tick` once a frame.
pub fn host(name: &str, library: &Library, calls: Calls) -> Vec<u8> {
  let code = code(calls);

  // The constant pool: a byte, then the order the programs taken from are set up in when a thread starts, a
  // 16-bit row less one for each (0x1C18200 reads it for any started program that takes from another).
  let mut pool = vec![0u8];
  let order = pool.len();
  pool.extend(0u16.to_le_bytes());
  // A thread's globals are the program's own, of which there are none, and then the library's.
  let globals = library.globals;
  let mut flags = FLAGS;
  let mut bitmap = 0;
  if globals != 0 {
    flags |= GLOBALS_BITMAP;
    pool.resize(pool.len().next_multiple_of(8), 0);
    bitmap = pool.len();
    let words = (globals / CELL).div_ceil(64) as usize;
    let references = library.references.iter().copied().chain(std::iter::repeat(0));
    pool.extend(references.take(words).flat_map(u64::to_le_bytes));
  }

  let mut file = File(vec![0; HEADER]);
  let pool_at = file.place(&pool);
  let code_at = file.place(&code);
  // A row for each program types are taken from, this one first and filled in by the game: what +0x114 of its
  // header says, its number, where its globals start in a thread's, and the first and the end of its types.
  let mut rows = vec![0u8; 24];
  rows.extend(u64::from(library.layout).to_le_bytes());
  for value in [library.number, 0, 0, library.types] {
    rows.extend(value.to_le_bytes());
  }
  let rows_at = file.place(&rows);
  // Where the game writes the map of the program's blocks: 16 bytes and 8 for the one block, the byte at +8 set
  // (0x4DA6330).
  let mut blocks = [0u8; 24];
  blocks[8] = 1;
  let blocks_at = file.place(&blocks);
  // The entry: the hash of its name, where its code is, and how many values it takes.
  let exports_at = file.place(&[0u8; 12]);
  file.0.resize(file.0.len().next_multiple_of(16), 0);

  let own = number(name);
  file.pointer(0x08, blocks_at);
  file.u32(0x10, own);
  file.u32(0x14, 1);
  for (index, word) in VERSION.into_iter().enumerate() {
    file.u32(0x18 + 4 * index, word);
  }
  file.u32(0x24, (own ^ BASE_KEY).rotate_left(12));
  // No function to run at each start of a thread or once for the program, and the latter marked as done.
  file.u32(0xBC, NONE);
  file.u32(0xC0, NONE);
  file.u32(0xC4, 1);
  file.u32(0xC8, 1);
  file.pointer(0xE8, code_at);
  file.pointer(0xF0, pool_at);
  file.u32(0xF8, code.len() as u32);
  file.u32(0xFC, pool.len() as u32);
  file.pointer(0x100, exports_at);
  file.u32(0x110, flags);
  file.u32(0x118, globals);
  file.u32(0x120, library.globals_align.max(CELL));
  file.u32(0x124, bitmap as u32);
  file.u32(0x12C, CELL);
  file.u32(0x130, order as u32);
  file.u32(0x140, 2);
  file.u32(0x144, 2);
  file.pointer(0x148, rows_at);
  // No statics.
  file.u32(0x160, 1);
  file.0
}

/// The file as the game keeps a program in memory at `at`, short of the last step, which is the game's own
/// (`builds::Programs::finish`): the pointers made real, and `vtable` where a program's table of functions goes.
/// The map of blocks is left out: the game frees what it lists when the program goes, and this memory is not the
/// game's to free (0x4FAF870).
pub fn placed(mut file: Vec<u8>, at: u64, vtable: u64) -> Vec<u8> {
  for pointer in POINTERS {
    let field = &mut file[pointer..pointer + 8];
    let to = u64::from_le_bytes(field.try_into().expect("eight bytes"));
    let real = if pointer == BLOCKS || to == 0 {
      0
    } else {
      to - IN_FILE + at
    };
    field.copy_from_slice(&real.to_le_bytes());
  }
  file[..8].copy_from_slice(&vtable.to_le_bytes());
  file
}
