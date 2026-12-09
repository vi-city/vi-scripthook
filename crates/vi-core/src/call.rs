//! `unsafe`: a handler is a function of the game, called through a pointer.

#![allow(unsafe_code)]

use std::fmt;

/// The game's layout (build 1.0.2.1). Cells are 8 bytes; an entity reference and a vector take two.
#[repr(C)]
pub struct CallContext {
  pub args: *mut u64,
  pub ret: *mut u64,
  /// A handler stores its own hash through `args` when this is negative, so `call` never passes that.
  pub argc: i32,
  pub retc: u32,
}

pub type Handler = unsafe extern "win64" fn(*mut CallContext);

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EntityRef(pub [u64; 2]);

impl EntityRef {
  pub fn is_null(self) -> bool {
    self.0 == [0, 0]
  }
}

/// A vector as the game lays one out: four floats, of which a position uses three. A handler reads and writes all 16
/// bytes behind a reference to one, so a reference to this is passed to it as it is. It writes them with an aligned
/// move, which faults at an address that is not a multiple of 16: checked at `0x140039B18` (`vmovaps [rsi], xmm0`),
/// where `GET_GROUND_Z_AND_NORMAL_FOR_3D_COORD` stores the normal, build 1.0.2.1.
#[repr(C, align(16))]
#[derive(Clone, Copy, Default)]
pub struct Vector3 {
  pub x: f32,
  pub y: f32,
  pub z: f32,
  /// Whatever a handler left in the fourth float: not part of the vector.
  unused: f32,
}

const _: () = assert!(size_of::<Vector3>() == 16 && align_of::<Vector3>() == 16);

impl Vector3 {
  pub const fn new(x: f32, y: f32, z: f32) -> Self {
    Self { x, y, z, unused: 0.0 }
  }

  /// `x` and `y` are the halves of the first cell, `z` the low half of the second.
  pub fn from_cells(cells: [u64; 2]) -> Self {
    let [x, y, z] = [cells[0] as u32, (cells[0] >> 32) as u32, cells[1] as u32].map(f32::from_bits);
    Self::new(x, y, z)
  }

  pub fn to_cells(self) -> [u64; 2] {
    let [x, y, z] = [self.x, self.y, self.z].map(f32::to_bits);
    [u64::from(x) | u64::from(y) << 32, u64::from(z)]
  }
}

impl PartialEq for Vector3 {
  fn eq(&self, other: &Self) -> bool {
    (self.x, self.y, self.z) == (other.x, other.y, other.z)
  }
}

impl fmt::Debug for Vector3 {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Vector3")
      .field("x", &self.x)
      .field("y", &self.y)
      .field("z", &self.z)
      .finish()
  }
}

/// Two floats in the halves of one cell. Checked in the handler of `GET_RADIAL_MENU_INPUT_DIRECTION`
/// (`0x1444FFFD0`), which returns one in a single cell, build 1.0.2.1.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vector2 {
  pub x: f32,
  pub y: f32,
}

impl Vector2 {
  pub fn from_cell(cell: u64) -> Self {
    Self {
      x: f32::from_bits(cell as u32),
      y: f32::from_bits((cell >> 32) as u32),
    }
  }

  pub fn to_cell(self) -> u64 {
    u64::from(self.x.to_bits()) | u64::from(self.y.to_bits()) << 32
  }
}

/// Four floats over two cells, as a quaternion is passed. Checked in the handler of `CONJUGATE_QUATERNION`
/// (`0x144D02530`), which copies 16 bytes of its two argument cells and writes 16 to its result, build 1.0.2.1.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vector4 {
  pub x: f32,
  pub y: f32,
  pub z: f32,
  pub w: f32,
}

impl Vector4 {
  pub fn from_cells(cells: [u64; 2]) -> Self {
    let [x, y, z, w] = [
      cells[0] as u32,
      (cells[0] >> 32) as u32,
      cells[1] as u32,
      (cells[1] >> 32) as u32,
    ]
    .map(f32::from_bits);
    Self { x, y, z, w }
  }

  pub fn to_cells(self) -> [u64; 2] {
    let [x, y, z, w] = [self.x, self.y, self.z, self.w].map(f32::to_bits);
    [u64::from(x) | u64::from(y) << 32, u64::from(z) | u64::from(w) << 32]
  }
}
