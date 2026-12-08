//! `unsafe`: a handler is a function of the game, called through a pointer.

#![allow(unsafe_code)]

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

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vector3 {
  pub x: f32,
  pub y: f32,
  pub z: f32,
}

impl Vector3 {
  /// `x` and `y` are the halves of the first cell, `z` the low half of the second.
  pub fn from_cells(cells: [u64; 2]) -> Self {
    Self::from_lanes([cells[0] as u32, (cells[0] >> 32) as u32, cells[1] as u32, 0].map(f32::from_bits))
  }

  pub fn to_cells(self) -> [u64; 2] {
    let [x, y, z, _] = self.to_lanes().map(f32::to_bits);
    [u64::from(x) | u64::from(y) << 32, u64::from(z)]
  }

  pub fn from_lanes([x, y, z, _]: [f32; 4]) -> Self {
    Self { x, y, z }
  }

  pub fn to_lanes(self) -> [f32; 4] {
    [self.x, self.y, self.z, 0.0]
  }
}
