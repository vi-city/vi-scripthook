use std::{
  ffi::{CStr, c_char},
  marker::PhantomData,
  mem, ptr,
};

/// A string as a command takes one: the argument cell points at this object.
///
/// A handler finds the characters at `+0x28`, or, when bit `0x04` of the byte at `+0x14` is set, behind the pointer
/// stored there. Checked in the handlers of `GET_HASH_KEY` and `PRINTSTRING`, build 1.0.2.1. Those read nothing else
/// of the object, so this holds only for parameters the catalog marks as unpacked strings.
#[repr(C)]
pub struct VmString<'a> {
  header: [u8; 0x14],
  flags: u8,
  unused: [u8; 0x13],
  characters: *const c_char,
  text: PhantomData<&'a CStr>,
}

const CHARACTERS_ELSEWHERE: u8 = 0x04;

const _: () =
  assert!(mem::offset_of!(VmString<'_>, flags) == 0x14 && mem::offset_of!(VmString<'_>, characters) == 0x28);

impl<'a> VmString<'a> {
  pub fn new(text: &'a CStr) -> Self {
    Self {
      header: [0; 0x14],
      flags: CHARACTERS_ELSEWHERE,
      unused: [0; 0x13],
      characters: text.as_ptr(),
      text: PhantomData,
    }
  }

  pub fn as_cell(&self) -> u64 {
    ptr::from_ref(self) as u64
  }
}
