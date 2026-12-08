//! The call of a native handler, against handlers written for the test.

// The handlers stand in for the game's, which are reached through raw pointers.
#![allow(unsafe_code)]

use vi_core::call::{CallContext, EntityRef, Vector3, call};

/// Returns the sum of its arguments and the counts it was given.
unsafe extern "win64" fn sum(context: *mut CallContext) {
  // SAFETY: `call` passes a context whose buffers hold `argc` and
  // `retc` cells.
  unsafe {
    let context = &mut *context;
    let args = std::slice::from_raw_parts(context.args, context.argc as usize);
    let ret = std::slice::from_raw_parts_mut(context.ret, context.retc as usize);
    ret[0] = args.iter().sum();
    ret[1] = (context.argc as u64) << 32 | u64::from(context.retc);
  }
}

/// Writes to its argument cells, as commands with reference arguments do.
unsafe extern "win64" fn clear_args(context: *mut CallContext) {
  // SAFETY: as in `sum`.
  unsafe {
    let context = &mut *context;
    std::slice::from_raw_parts_mut(context.args, context.argc as usize).fill(0);
  }
}

#[test]
fn passes_cells_and_their_counts() {
  let mut ret = [0u64; 2];
  // SAFETY: `sum` reads three cells and writes two.
  unsafe { call(sum, &mut [1, 2, 39], &mut ret) };
  assert_eq!(ret, [42, 3 << 32 | 2]);
}

#[test]
fn a_handler_can_write_to_its_arguments() {
  let mut args = [7u64, 8];
  // SAFETY: `clear_args` writes the two cells it is given.
  unsafe { call(clear_args, &mut args, &mut []) };
  assert_eq!(args, [0, 0]);
}

#[test]
fn a_vector_is_three_floats_over_two_cells() {
  let cells = [
    u64::from(1.5f32.to_bits()) | u64::from((-2.0f32).to_bits()) << 32,
    u64::from(1024.25f32.to_bits()) | 0xFFFF_FFFF << 32,
  ];
  assert_eq!(
    Vector3::from_cells(cells),
    Vector3 {
      x: 1.5,
      y: -2.0,
      z: 1024.25
    }
  );
}

#[test]
fn only_the_all_zero_reference_is_null() {
  assert!(EntityRef::default().is_null());
  assert!(!EntityRef([0, 1]).is_null());
  assert!(!EntityRef([1, 0]).is_null());
}
