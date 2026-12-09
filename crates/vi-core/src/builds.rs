use crate::pe::PeHeaders;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KnownBuild {
  pub version: &'static str,
  pub time_date_stamp: u32,
  pub size_of_image: u32,
  pub programs: Programs,
  pub managed: Managed,
}

/// Where a build has what it takes to make an object of its script VM and to keep one from the VM's collector,
/// by RVA. Read in IDA.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Managed {
  /// `void (object** out, type*)`: a new object of a type of the VM, as the interpreter makes one.
  pub new_object: u32,
  /// `u32 (block*, object**, bool same)`: takes a handle of the block for the object, and returns its index, or
  /// the block's capacity where none is left. The engine holds a task that has not ended by such a handle.
  pub take_handle: u32,
  /// `void (table*, u32 handle, bool later)`: gives a handle back.
  pub release_handle: u32,
  /// `void (lock*)`, each: the game's lock, taken around a handle given back.
  pub lock: u32,
  pub unlock: u32,
  /// The VM's heaps, a pointer each, and what is known of each heap's state, a pointer each: the scripts' is the
  /// third of both.
  pub heaps: u32,
  pub heap_states: u32,
  /// The VM's own types, 136 bytes each.
  pub builtin_types: u32,
  /// The methods of `System.Threading.CancellationTokenSource`, the VM's own type 60: each a handler that takes
  /// the source.
  pub source_new: u32,
  pub source_cancel: u32,
  pub source_dispose: u32,
}

/// Where a build keeps its script programs and the functions that place one, by RVA: what it takes to put a
/// program into the game that the game did not load itself. Read in IDA (vi-decompiler,
/// `.tmp/authoring/LOADING.md`, which says what each does and what it requires).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Programs {
  /// `program* (u32 number)`: the loaded program of this number, or null.
  pub by_number: u32,
  /// `void (program*)`: the last step of placing a program, once its pointers are real: it fills in the rows of
  /// the programs it takes from, each of which must be loaded.
  pub finish: u32,
  /// `u32* (store*, u32* handle, u32 number)`: takes a free slot of the store for the program of this number.
  pub add_slot: u32,
  /// `slot* (store*, u32 handle)`: the slot, whose first eight bytes are the program's address.
  pub slot: u32,
  /// `void (program*)`: one more holder of the program, which must be in the store.
  pub add_reference: u32,
  /// `thread* (u32 number)`: the script thread of this number, or null.
  pub thread_by_number: u32,
  /// The store of programs, and the table of functions its first eight bytes point at.
  pub store: u32,
  pub store_vtable: u32,
  /// The table of functions a placed program's first eight bytes point at.
  pub program_vtable: u32,
}

pub const KNOWN_BUILDS: &[KnownBuild] = &[KnownBuild {
  version: "1.0.2.1",
  time_date_stamp: 0x6AF7_83D4,
  size_of_image: 0x0B06_D000,
  programs: Programs {
    by_number: 0x052F_FC50,
    finish: 0x03E0_9470,
    add_slot: 0x0299_4200,
    slot: 0x04DA_24A0,
    add_reference: 0x01CC_36E0,
    thread_by_number: 0x04F6_1F30,
    store: 0x09DD_7BC8,
    store_vtable: 0x0630_9050,
    program_vtable: 0x0654_FD08,
  },
  managed: Managed {
    new_object: 0x007C_D470,
    take_handle: 0x0186_81E0,
    release_handle: 0x00C1_8C80,
    lock: 0x0000_4B40,
    unlock: 0x04D9_DAB0,
    heaps: 0x0ABC_3C20,
    heap_states: 0x0ABC_3C38,
    builtin_types: 0x0ABC_3CB0,
    source_new: 0x012D_E5B0,
    source_cancel: 0x0180_6590,
    source_dispose: 0x00EE_2010,
  },
}];

pub fn identify(headers: &PeHeaders) -> Option<&'static KnownBuild> {
  KNOWN_BUILDS
    .iter()
    .find(|build| build.time_date_stamp == headers.time_date_stamp && build.size_of_image == headers.size_of_image)
}

pub fn is_game_pdb(path: &str) -> bool {
  const GAME_PDB: &str = "game_scarlett_master.pdb";
  path
    .rsplit(['/', '\\'])
    .next()
    .is_some_and(|file| file.eq_ignore_ascii_case(GAME_PDB))
}
