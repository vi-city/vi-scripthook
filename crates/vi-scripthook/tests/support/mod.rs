//! Programs as the game keeps them in memory, as much of one as the scripthook reads.

// Each file of tests uses its own part of this.
#![allow(dead_code)]

use vi_scripthook::context::Program;

pub mod game;
pub mod vm;

/// `System.Threading.Tasks.Task`1<long>` and `Task`1<RSGS.Core.Ped>`, by the hashes of their names.
pub const TASK_OF_LONG: u64 = 0x5FA2_66B6_8FCB_8861;
pub const TASK_OF_PED: u64 = 0x50C4_00F3_3D4A_0D55;

const TYPE: usize = 136;

/// A program as the game keeps one, as much of it as is read: its number, its types sorted by the hash of their
/// names, and the rows of the programs it takes types from. The rows are filled in once every program has an
/// address.
pub struct Built {
  pub bytes: Vec<u64>,
  types: Vec<u64>,
  pub rows: Vec<u64>,
}

impl Built {
  pub fn new(number: u32, mut hashes: Vec<u64>) -> Self {
    hashes.sort_unstable();
    let mut types = vec![0u64; hashes.len() * TYPE / 8];
    for (index, hash) in hashes.iter().enumerate() {
      types[index * TYPE / 8 + 2] = *hash;
    }
    let mut bytes = vec![0u64; 0x150 / 8];
    bytes[0x10 / 8] = u64::from(number);
    // The count is the upper half of the eight bytes at +0x28.
    bytes[0x28 / 8] = (hashes.len() as u64) << 32;
    bytes[0x30 / 8] = types.as_ptr() as u64;
    Self {
      bytes,
      types,
      rows: Vec::new(),
    }
  }

  pub fn at(&self) -> usize {
    self.bytes.as_ptr() as usize
  }

  /// Writes what the collector needs of the type at `index`, at +0x08 of it, and the address of the type it
  /// extends, at +0x20.
  pub fn describe(&mut self, index: usize, collected: u64, extends: usize) {
    self.types[index * TYPE / 8 + 1] = collected;
    self.types[index * TYPE / 8 + 4] = extends as u64;
  }

  /// `imports` are a program's address and the first index its types have in this one, this program first.
  pub fn import(&mut self, imports: &[(usize, u32)]) {
    self.rows = imports
      .iter()
      .flat_map(|(program, first)| {
        // The first and the end of the indices the program's types have here, in the halves of eight bytes.
        let end = first + Program::at(*program).type_count().unwrap_or_default();
        [*program as u64, 0, u64::from(*first) | u64::from(end) << 32]
      })
      .collect();
    // The count is the upper half of the eight bytes at +0x140.
    self.bytes[0x140 / 8] = (imports.len() as u64) << 32;
    self.bytes[0x148 / 8] = self.rows.as_ptr() as u64;
  }
}

/// The library every script takes the tasks' types from, and a script that does.
pub fn library_and_script() -> (Built, Built) {
  let mut library = Built::new(
    0x4839_1B87,
    vec![0x1111, TASK_OF_PED, TASK_OF_LONG, u64::MAX - 5, 0x2222],
  );
  let mut script = Built::new(0x0000_0042, vec![0x3333, 0x4444]);
  library.import(&[(library.at(), 0)]);
  script.import(&[(script.at(), 0), (library.at(), 2)]);
  (library, script)
}

/// Gives the library globals of its own, and the script the bits of which cells of a thread's globals hold
/// references. Returns the script's constant pool, which must live as long as the script is read.
pub fn with_globals(library: &mut Built, script: &mut Built) -> Vec<u64> {
  // The library: what +0x114 says, 72 cells of globals of its own, aligned to 16 bytes.
  library.bytes[0x110 / 8] = 0xAABB_CCDD << 32;
  library.bytes[0x118 / 8] = 576 << 32;
  library.bytes[0x120 / 8] = 16;
  // The script's globals: five cells of its own, then the library's, from byte 40 on. Its pool has the bit of
  // each cell that holds a reference, 16 bytes in: the library's first, fourth, 65th and last. The order its
  // libraries are set up in is one byte into the pool, as in a program threads are started on.
  let pool = vec![0u64, 0, 1 << 5 | 1 << 8, 1 << (69 - 64) | 1 << (76 - 64)];
  script.bytes[0xF0 / 8] = pool.as_ptr() as u64;
  script.bytes[0x110 / 8] = 0x192;
  script.bytes[0x120 / 8] = 16 << 32;
  script.bytes[0x130 / 8] = 1;
  script.rows[4] = 0x4839_1B87 | 40 << 32;
  pool
}
