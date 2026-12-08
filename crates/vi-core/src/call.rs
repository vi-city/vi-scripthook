#![allow(unsafe_code)]
//! Calling a native command handler, and the values that cross the call.
//!
//! `unsafe` because a handler is a function of the game, reached through a pointer: nothing here can check what it
//! does with the cells it is given.
//!
//! The script VM passes everything in 8-byte cells. A handler receives one
//! pointer to a [`CallContext`], reads its arguments from `args` and writes
//! its result to `ret`. Wide values take two cells: an entity reference, and a
//! vector (three floats and padding).

/// What a handler is called with. The layout is the game's.
#[repr(C)]
pub struct CallContext {
  /// The argument cells.
  pub args: *mut u64,
  /// Where the result cells go.
  pub ret: *mut u64,
  /// How many argument cells. A handler stores its own hash through `args` when this is negative, so [`call`]
  /// never passes that.
  pub argc: i32,
  /// How many result cells.
  pub retc: u32,
}

pub type Handler = unsafe extern "win64" fn(*mut CallContext);

/// Calls `handler` with `args`, and has it write its result to `ret`.
///
/// # Safety
///
/// `handler` must be a native command handler of the running game, and the
/// lengths of `args` and `ret` must be the cell counts that command takes and
/// returns: a handler reads and writes that many cells without checking.
/// Whatever else the command needs to be safe (a valid entity, the right
/// thread) is the caller's to guarantee as well.
pub unsafe fn call(handler: Handler, args: &mut [u64], ret: &mut [u64]) {
  let mut context = CallContext {
    args: args.as_mut_ptr(),
    ret: ret.as_mut_ptr(),
    argc: i32::try_from(args.len()).expect("a native takes a handful of cells"),
    retc: u32::try_from(ret.len()).expect("a native returns a handful of cells"),
  };
  // SAFETY: the context points at live buffers of the lengths it states,
  // and the caller vouches for the handler and those lengths.
  unsafe { handler(&mut context) }
}

/// The script VM's reference to an entity: two opaque cells. All zero means
/// no entity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EntityRef(pub [u64; 2]);

impl EntityRef {
  pub fn is_null(self) -> bool {
    self.0 == [0, 0]
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vector3 {
  pub x: f32,
  pub y: f32,
  pub z: f32,
}

impl Vector3 {
  /// A vector as a handler returns it: `x`, `y`, `z` and a fourth lane, four
  /// bytes each, over two cells.
  pub fn from_cells(cells: [u64; 2]) -> Self {
    let lane = |cell: u64, high: bool| f32::from_bits((cell >> if high { 32 } else { 0 }) as u32);
    Self {
      x: lane(cells[0], false),
      y: lane(cells[0], true),
      z: lane(cells[1], false),
    }
  }
}
