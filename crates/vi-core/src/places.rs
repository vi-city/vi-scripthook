use std::fmt;

use crate::{
  pattern::{Pattern, PatternError},
  pe::ImageView,
  vm::{self, VmError},
};

/// Where a place is, from the one spot in the image's code where its pattern is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum At {
  /// So many bytes into the pattern.
  Offset(u32),
  /// Where an instruction of the pattern leads, a call or one that names data: the four bytes of its distance are
  /// at `operand` of the pattern, and the distance is from `end`, where the instruction ends.
  Target { operand: u32, end: u32 },
}

/// A place in the game's image, told by code and not by where one build has it. The code is the place's own, or
/// code that refers to it where its own is not the only one of its shape. What moves when the game is linked
/// again is left open in the pattern (`??`), and so is every read of the TEB's TLS array, which larp replaces
/// with a call when it loads the image: it changes 4,500 other spots of the code too (read out of the running
/// game, build 1.0.2.1), so a pattern is checked against the game as larp runs it and not against the file alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
  pub name: &'static str,
  pub pattern: &'static str,
  pub at: At,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
  Pattern(PatternError),
  Search(VmError),
  /// The pattern is there, and what it leads to is not in the image.
  Outside,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceError {
  pub place: &'static str,
  pub why: Why,
}

impl fmt::Display for PlaceError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match &self.why {
      Why::Pattern(error) => write!(f, "{}: {error}", self.place),
      Why::Search(error) => write!(f, "{}: {error}", self.place),
      Why::Outside => write!(f, "{}: its code leads out of the image", self.place),
    }
  }
}

impl std::error::Error for PlaceError {}

impl Place {
  pub const fn at_start(name: &'static str, pattern: &'static str) -> Self {
    Self {
      name,
      pattern,
      at: At::Offset(0),
    }
  }

  /// The RVA of the place.
  pub fn find(&self, image: &ImageView<'_>) -> Result<u32, PlaceError> {
    let fail = |why| PlaceError { place: self.name, why };
    let pattern = Pattern::parse(self.pattern).map_err(|error| fail(Why::Pattern(error)))?;
    let start = vm::find_unique(image, &pattern).map_err(|error| fail(Why::Search(error)))?;
    let rva = match self.at {
      At::Offset(offset) => start.checked_add(offset),
      At::Target { operand, end } => start
        .checked_add(operand)
        .and_then(|at| image.slice(at, 4))
        .and_then(|bytes| bytes.try_into().ok())
        .and_then(|bytes| {
          let leads = i64::from(start) + i64::from(end) + i64::from(i32::from_le_bytes(bytes));
          u32::try_from(leads).ok()
        }),
    };
    rva
      .filter(|rva| *rva < image.headers().size_of_image)
      .ok_or_else(|| fail(Why::Outside))
  }
}

/// Where the game keeps its script programs and the functions that place one, by RVA: what it takes to put a
/// program into the game that the game did not load itself. Read in IDA on build 1.0.2.1 (vi-decompiler,
/// `.tmp/authoring/LOADING.md`, which says what each does and what it requires), where the RVAs are the ones
/// beside the patterns.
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

// 0x52FFC50.
const BY_NUMBER: Place = Place::at_start(
  "the program of a number",
  "89 CA 48 8B 0D ?? ?? ?? ?? 4C 8D 05 ?? ?? ?? ?? 48 8B 01 48 8B 40 18",
);
// 0x3E09470. It begins by comparing the program's version with 0x6F.
const FINISH: Place = Place::at_start(
  "the last step of placing a program",
  "56 57 53 48 83 EC 30 66 83 79 18 6F",
);
// 0x2994200. Another function is its twin up to the jump the pattern ends with (0x18061D0).
const ADD_SLOT: Place = Place::at_start(
  "a new slot of the store of programs",
  "41 56 56 57 53 48 83 EC 28 48 8B 41 58 48 89 D6 44 89 C7 48 8D 51 38 49 B9 00 00 00 00 FF FF FF FF 49 89 C0 41 83 \
   F8 FE 0F 84 9D 00 00 00",
);
// 0x4DA24A0.
const SLOT: Place = Place::at_start(
  "a slot of the store of programs",
  "89 D0 25 FF FF 3F 00 3D FF FF 3F 00 74 26",
);
// 0x1CC36E0.
const ADD_REFERENCE: Place = Place::at_start(
  "one more holder of a program",
  "41 B8 01 00 00 00 48 89 CA F0 44 0F C1 41 14",
);
// 0x4F61F30.
const THREAD_BY_NUMBER: Place = Place::at_start(
  "the script thread of a number",
  "56 48 83 EC 20 85 C9 75 08 31 C0 48 83 C4 20 5E C3 89 CE 48 8D 0D",
);
// 0x9DD7BC8, as 0x64F50 takes its address.
const STORE: Place = Place {
  name: "the store of programs",
  pattern: "48 8D 0D ?? ?? ?? ?? 4C 89 C3 E8 ?? ?? ?? ?? 48 85 C0 0F 84 90 03 00 00",
  at: At::Target { operand: 3, end: 7 },
};
// 0x6309050, as 0x29918F0 puts it into the store.
const STORE_VTABLE: Place = Place {
  name: "the functions of the store of programs",
  pattern: "48 8D 05 ?? ?? ?? ?? 48 8D 0D ?? ?? ?? ?? 48 8D 15 ?? ?? ?? ?? C5 F8 57 C0 48 89 05 ?? ?? ?? ?? 48 89 15",
  at: At::Target { operand: 3, end: 7 },
};
// 0x654FD08, as 0x197CB90 puts it into a program.
pub const PROGRAM_VTABLE: Place = Place {
  name: "the functions of a program",
  pattern: "48 8D 05 ?? ?? ?? ?? 48 89 CE 48 89 01 48 8B 89 58 01 00 00",
  at: At::Target { operand: 3, end: 7 },
};

impl Programs {
  pub fn find(image: &ImageView<'_>) -> Result<Self, PlaceError> {
    Ok(Self {
      by_number: BY_NUMBER.find(image)?,
      finish: FINISH.find(image)?,
      add_slot: ADD_SLOT.find(image)?,
      slot: SLOT.find(image)?,
      add_reference: ADD_REFERENCE.find(image)?,
      thread_by_number: THREAD_BY_NUMBER.find(image)?,
      store: STORE.find(image)?,
      store_vtable: STORE_VTABLE.find(image)?,
      program_vtable: PROGRAM_VTABLE.find(image)?,
    })
  }
}

/// Where the game has what it takes to make an object of its script VM and to keep one from the VM's collector,
/// by RVA. Read in IDA on build 1.0.2.1, where the RVAs are the ones beside the patterns.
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

// 0x7CD470.
const NEW_OBJECT: Place = Place::at_start(
  "a new object of the VM",
  "56 57 53 48 83 EC 30 48 8D 5C 24 28 48 89 CE 48 89 D7 48 89 D1 4C 8D 44 24 20",
);
// 0x18681E0.
const TAKE_HANDLE: Place = Place::at_start(
  "a handle of an object taken",
  "41 57 41 56 41 55 41 54 56 57 53 49 89 CA",
);
// 0xC18C80.
const RELEASE_HANDLE: Place = Place::at_start(
  "a handle of an object given back",
  "41 56 56 57 55 53 48 83 EC 30 85 D2 0F 89 F0 01 00 00",
);
// 0x4B40.
const LOCK: Place = Place::at_start(
  "the game's lock taken",
  "41 57 41 56 56 57 55 53 48 83 EC 28 8B 69 1C 48 8B 19",
);
// 0x4D9DAB0.
const UNLOCK: Place = Place::at_start(
  "the game's lock let go",
  "48 8B 01 FF 49 10 75 2A 49 B8 00 00 00 00 FF FF FF FF",
);
// 0xABC3C20, as 0x65740 reads it.
const HEAPS: Place = Place {
  name: "the VM's heaps",
  pattern: "48 8B 05 ?? ?? ?? ?? 48 8B 80 80 39 00 00 48 89 01",
  at: At::Target { operand: 3, end: 7 },
};
// 0xABC3C38, as 0x40468C0 writes the fourth of the pointers at the heaps.
const HEAP_STATES: Place = Place {
  name: "the states of the VM's heaps",
  pattern: "89 AF 98 00 00 00 C7 87 A4 00 00 00 E8 03 00 00 48 89 3D ?? ?? ?? ??",
  at: At::Target { operand: 19, end: 23 },
};
// 0xABC3CB0, as 0x7C6060 takes its address.
const BUILTIN_TYPES: Place = Place {
  name: "the VM's own types",
  pattern: "48 8D 0D ?? ?? ?? ?? 48 01 C1 48 39 F1 0F 94 C0",
  at: At::Target { operand: 3, end: 7 },
};
// 0x12DE5B0.
const SOURCE_NEW: Place = Place::at_start(
  "a cancellation source made",
  "56 48 83 EC 30 48 8B 01 48 89 CE 48 8B 08 48 8B 05 ?? ?? ?? ?? 48 8D 90 FF FF 1F 00 48 39 C8 48 89 4C 24 20",
);
// 0x1806590 and 0xEE2010: each is one of six functions alike but for where their call leads, so it is found where
// 0x5DBC0A0 lists the methods of the type, the first by the method's hash (0x6E96310E) beside it.
const SOURCE_CANCEL: Place = Place {
  name: "a cancellation source cancelled",
  pattern: "48 8D 05 ?? ?? ?? ?? 48 8D 0D ?? ?? ?? ?? BA 0E 31 96 6E 41 B9 13 00 00 80",
  at: At::Target { operand: 3, end: 7 },
};
const SOURCE_DISPOSE: Place = Place {
  name: "a cancellation source disposed of",
  pattern: "41 BE 14 00 00 00 48 8D 05 ?? ?? ?? ?? 48 8D 0D",
  at: At::Target { operand: 9, end: 13 },
};

impl Managed {
  pub fn find(image: &ImageView<'_>) -> Result<Self, PlaceError> {
    Ok(Self {
      new_object: NEW_OBJECT.find(image)?,
      take_handle: TAKE_HANDLE.find(image)?,
      release_handle: RELEASE_HANDLE.find(image)?,
      lock: LOCK.find(image)?,
      unlock: UNLOCK.find(image)?,
      heaps: HEAPS.find(image)?,
      heap_states: HEAP_STATES.find(image)?,
      builtin_types: BUILTIN_TYPES.find(image)?,
      source_new: SOURCE_NEW.find(image)?,
      source_cancel: SOURCE_CANCEL.find(image)?,
      source_dispose: SOURCE_DISPOSE.find(image)?,
    })
  }
}
