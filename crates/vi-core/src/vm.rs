//! Game functions located by their code rather than by a command's hash.

use std::fmt;

use crate::{
  pattern::Pattern,
  pe::{ImageView, SECTION_EXECUTE},
  places::{At, Place, PlaceError, Why},
};

/// The function that resolves a two-cell Entity handle to the engine's object, after checking its runtime type
/// (`engine_object* (handle*)`). Build 1.0.2.1, IDA 0x140350170: found where 0x140350100 calls it, since another
/// function has the same code but for the call it makes (0x14026ADB0), and its code is then checked.
pub fn entity_resolver(image: &ImageView<'_>) -> Result<u32, PlaceError> {
  const CALLED: Place = Place {
    name: "the entity resolver",
    pattern: "E8 ?? ?? ?? ?? 48 89 F1 48 89 C2 41 89 D8 48 83 C4 38",
    at: At::Target { operand: 1, end: 5 },
  };
  const BODY: &str = "56 48 83 EC 20 E8 ?? ?? ?? ?? 48 85 C0 74 1E 48 89 C6 48 8B 00 BA 14 96 38 B1 48 89 F1 FF 50 08 \
                      84 C0 74 09 48 89 F0 48 83 C4 20 5E C3";
  let rva = CALLED.find(image)?;
  let body = Pattern::parse(BODY).expect("the entity resolver pattern is well formed");
  let is_it = image.slice(rva, body.len()).is_some_and(|code| body.matches(code));
  is_it.then_some(rva).ok_or(PlaceError {
    place: CALLED.name,
    why: Why::Search(VmError::NotFound),
  })
}

/// The start of the function a script's calls of the methods of the VM's own types go through: it finds the
/// method's handler by the method's index and calls it with a `CallContext`. A script's calls of the game's
/// commands do not: the interpreter calls a command's handler itself (0x3DE7411). Checked in IDA on build
/// 1.0.2.1, where it is at RVA `0x3DE2250`, called from the interpreter loop (`0x3DE2550`) and from the VM's
/// `invoke` (`0x3DE1F10`). Signature: `u32 (vm*, u32 method, u64* args, u64* ret, i32 argc)`, `argc` -1 for the
/// method's own count. The `??` are the `jb` past the table lookup and the table's RIP-relative address.
pub const DISPATCH: &str = "41 56 56 57 55 53 48 83 EC 40 8B AC 24 90 00 00 00 4C 89 CB 4D 89 C6 89 D7 48 89 CE \
                            0F BA E2 1E 72 ?? B8 10 0E 00 00 4C 8D 05 ?? ?? ?? ?? C4 E2 78 F7 CF 0F B7 C7 89 CA \
                            C1 E0 05 C1 E2 07 48 8D 0C CA 49 03 44 08 28";

/// The hash `GET_FRAME_COUNT` answers to, whose handler leads to the frame counter.
pub const GET_FRAME_COUNT: u64 = 0x030E_FF3E_8820_56A7;

/// How far into the handler of `GET_FRAME_COUNT` its call of the counter's reader may be. On build 1.0.2.1 it is
/// at +0x0E, after the `argc` test: `call reader`, and the reader is `mov eax, [rip+counter]; ret`.
const READER_CALL_WITHIN: usize = 0x20;
const CALL_REL32: u8 = 0xE8;
/// `mov eax, [rip+disp32]`, then `ret`.
const READ_COUNTER: [u8; 2] = [0x8B, 0x05];
const RET: u8 = 0xC3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VmError {
  NotFound,
  /// The pattern is at more than one place, by RVA.
  Ambiguous(Vec<u32>),
}

impl fmt::Display for VmError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      VmError::NotFound => f.write_str("not found"),
      VmError::Ambiguous(rvas) => {
        let rvas: Vec<String> = rvas.iter().map(|rva| format!("{rva:#X}")).collect();
        write!(f, "found at {} places: {}", rvas.len(), rvas.join(", "))
      }
    }
  }
}

impl std::error::Error for VmError {}

/// The RVA of the one place in the image's code where `pattern` is.
pub fn find_unique(image: &ImageView<'_>, pattern: &Pattern) -> Result<u32, VmError> {
  let mut found = Vec::new();
  for section in &image.headers().sections {
    if section.characteristics & SECTION_EXECUTE == 0 {
      continue;
    }
    let Some(code) = image.slice_from(section.rva) else {
      continue;
    };
    let code = &code[..code.len().min(section.virtual_size as usize)];
    found.extend(
      pattern
        .find_all(code)
        .filter_map(|at| section.rva.checked_add(u32::try_from(at).ok()?)),
    );
  }
  match found.as_slice() {
    [] => Err(VmError::NotFound),
    [rva] => Ok(*rva),
    _ => Err(VmError::Ambiguous(found)),
  }
}

/// The RVA of the function every method call goes through.
pub fn dispatch(image: &ImageView<'_>) -> Result<u32, VmError> {
  let pattern = Pattern::parse(DISPATCH).expect("the dispatch pattern is well formed");
  find_unique(image, &pattern)
}

/// How the game's code gets the array of a thread's TLS blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TlsRead {
  /// `mov rax, gs:[0x58]`, as the executable file has it.
  Teb,
  /// A call of a function the loader put where the read was. Larp does so, and its function is in a page before
  /// the image (read in the running game, build 1.0.2.1). `target` is where the function is, from the image's
  /// base.
  Call { target: i64 },
}

impl TlsRead {
  pub const LEN: usize = 9;

  /// The read whose bytes are `code`, at `rva` of the image.
  pub fn at(code: &[u8], rva: u32) -> Option<Self> {
    match *code {
      [0x65, 0x48, 0x8B, 0x04, 0x25, 0x58, 0x00, 0x00, 0x00] => Some(Self::Teb),
      // The call, and a `nop` of four bytes over the rest of the read.
      [0xE8, a, b, c, d, 0x0F, 0x1F, 0x40, 0x00] => Some(Self::Call {
        target: i64::from(rva) + 5 + i64::from(i32::from_le_bytes([a, b, c, d])),
      }),
      _ => None,
    }
  }
}

/// The bytes of a function a loader calls in place of a TLS read: as many as [`tls_array_offset`] looks at.
pub const TLS_FUNCTION_LEN: usize = 17;

/// How far the array of TLS blocks the game's code is given is from the TEB's own, by the function a loader calls
/// in place of the read: `mov rax, gs:[0x58]; lea rax, [rax + offset]; ret`. Larp's gives 0xB0.
pub fn tls_array_offset(function: &[u8]) -> Option<usize> {
  match *function.get(..TLS_FUNCTION_LEN)? {
    [
      0x65,
      0x48,
      0x8B,
      0x04,
      0x25,
      0x58,
      0x00,
      0x00,
      0x00,
      0x48,
      0x8D,
      0x80,
      a,
      b,
      c,
      d,
      0xC3,
    ] => {
      let offset = usize::try_from(i32::from_le_bytes([a, b, c, d])).ok()?;
      // An array of pointers begins at a pointer's boundary.
      offset.is_multiple_of(size_of::<usize>()).then_some(offset)
    }
    _ => None,
  }
}

/// The code that shows where a script thread's TLS block keeps what the VM's collector goes by, each found by
/// the offsets it uses: the dispatcher counting a native in (block +0x1470 is the VM, whose number is at +0x3988,
/// and the count is at +0x1270 by that number), the collector's read gate (+0x1460), the read of the count, and
/// the lookup of the current script (+0x1478, whose thread is at +8 and has its registry ID at +0x348). Build
/// 1.0.2.1: 0x3DE22E3, 0x671607, 0x3E1B0E3 and 0x4F61F09. The first begins with the dispatcher's read of the TLS
/// array, which is left open.
const DISPATCH_TLS_READ: Place = Place::at_start(
  "the dispatcher's count of a native",
  "?? ?? ?? ?? ?? ?? ?? ?? ?? 48 8B 18 48 8B 83 70 14 00 00 8B 80 88 39 00 00 FF 84 83 70 12 00 00",
);
const TLS_LAYOUT: [Place; 3] = [
  Place::at_start(
    "the collector's read gate",
    "E8 ?? ?? ?? ?? ?? ?? ?? ?? ?? ?? ?? ?? ?? 41 8B 86 88 39 00 00 48 8B 09 83 BC 81 60 14 00 00 00",
  ),
  Place::at_start(
    "the read of the count of natives",
    "8B 89 88 39 00 00 48 8B 00 83 BC 88 70 12 00 00 00",
  ),
  Place::at_start(
    "the lookup of the current script",
    "48 8B 00 48 8B 90 78 14 00 00 31 C0 48 85 D2 75 03 89 01 C3 48 8B 42 08 8B 80 48 03 00 00",
  ),
];

/// Checks that the image has the TLS accesses of the dispatcher, the collector and the lookup of the current
/// script, and gives the RVA of the dispatcher's read of the TLS array: [`TlsRead::LEN`] bytes, which
/// [`TlsRead::at`] reads once a loader has made of them what it makes.
pub fn native_stack_roots(image: &ImageView<'_>) -> Result<u32, PlaceError> {
  for place in &TLS_LAYOUT {
    place.find(image)?;
  }
  DISPATCH_TLS_READ.find(image)
}

/// The VM's read-only search of a program's types, `type* (program*, u64 hash)`. Build 1.0.2.1, IDA 0x140C275F0.
pub fn script_type_lookup(image: &ImageView<'_>) -> Result<u32, PlaceError> {
  Place::at_start(
    "the search of a program's types",
    "56 57 53 48 83 EC 20 48 89 CF 8B 89 C8 00 00 00 48 89 D6",
  )
  .find(image)
}

/// The table of functions a script thread of the game's pool has. Build 1.0.2.1, 0x146308290, as 0x1417CAD10
/// puts it into a thread.
pub fn thread_vtable(image: &ImageView<'_>) -> Result<u32, PlaceError> {
  Place {
    name: "the functions of a script thread",
    pattern: "48 8D 05 ?? ?? ?? ?? C5 F8 57 C0 48 8D 8E 10 04 00 00",
    at: At::Target { operand: 3, end: 7 },
  }
  .find(image)
}

/// The RVA of the game's frame counter, a 32-bit number one higher each frame: what `GET_FRAME_COUNT` returns. It
/// is found from that command's handler, at `handler`, which reads it through a function of its own.
pub fn frame_counter(image: &ImageView<'_>, handler: u32) -> Result<u32, VmError> {
  let code = image.slice(handler, READER_CALL_WITHIN).ok_or(VmError::NotFound)?;
  // The first call in the handler is the reader's; a byte that only looks like a call leads to code that is not it.
  (0..code.len().saturating_sub(4))
    .filter(|&at| code[at] == CALL_REL32)
    .find_map(|at| counter_read_by(image, call_target(image, handler, at)?))
    .ok_or(VmError::NotFound)
}

fn counter_read_by(image: &ImageView<'_>, reader: u32) -> Option<u32> {
  let code = image.slice(reader, 7)?;
  if code[..2] != READ_COUNTER || code[6] != RET {
    return None;
  }
  let disp = i32::from_le_bytes(code[2..6].try_into().ok()?);
  reader.checked_add(6)?.checked_add_signed(disp)
}

/// Where the `call rel32` at `at` bytes into the function at `function` leads.
fn call_target(image: &ImageView<'_>, function: u32, at: usize) -> Option<u32> {
  let code = image.slice(function, at + 5)?;
  if code[at] != CALL_REL32 {
    return None;
  }
  let rel = i32::from_le_bytes(code[at + 1..at + 5].try_into().ok()?);
  function
    .checked_add(u32::try_from(at + 5).ok()?)?
    .checked_add_signed(rel)
}
