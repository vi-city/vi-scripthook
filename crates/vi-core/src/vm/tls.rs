//! Thread-local storage used to track active natives and their VM roots.

use crate::{
  pe::ImageView,
  places::{Place, PlaceError},
};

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
