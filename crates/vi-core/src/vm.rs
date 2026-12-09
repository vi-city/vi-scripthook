//! Two places in the game's script VM that are found by their code rather than by a command's hash.

use std::fmt;

use crate::{
  pattern::Pattern,
  pe::{ImageView, SECTION_EXECUTE},
};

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
