//! `unsafe`: the code the test placed is called.

#![allow(unsafe_code)]

use vi_process::code;

#[test]
fn code_is_placed_within_the_range_asked_for_and_runs_there() {
  // mov eax, 42; ret
  let answer = [0xB8, 42, 0, 0, 0, 0xC3];
  // Within 4 GB past this test's own code, as a jump for a program of the game is placed past the game's image.
  let from = code_is_placed_within_the_range_asked_for_and_runs_there as *const () as usize;
  let within = from..from + (1 << 32);

  let at = code::place(&answer, within.clone()).expect("somewhere in 4 GB is free");
  assert!(within.contains(&at));
  // SAFETY: the code just placed, which takes nothing and returns a number.
  let placed: extern "win64" fn() -> u32 = unsafe { std::mem::transmute(at) };
  assert_eq!(placed(), 42);

  let elsewhere = code::place(&answer, within).expect("and somewhere else");
  assert_ne!(elsewhere, at);
}

#[test]
fn nothing_is_placed_where_there_is_no_room() {
  assert_eq!(code::place(&[0xC3], 0x1000..0x1000), None);
  assert_eq!(code::place(&[0xC3; 0x1001], 0x1_0000_0000..0x2_0000_0000), None);
  assert_eq!(code::place(&[0xC3], usize::MAX - 0x100..usize::MAX), None);
}
