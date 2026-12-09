//! Engine ABI for the two direction command constructors in build 1.0.2.1.

mod routines;
#[cfg(test)]
mod tests;

pub use routines::*;

#[derive(Clone, Copy)]
pub struct ManagedType {
  pub descriptor: u32,
  pub vtable: u32,
  pub hash: u64,
  pub name: u32,
  pub bytes: u16,
  pub alignment_log2: u8,
  pub gc: u64,
}

pub const SOURCE: ManagedType = ManagedType {
  descriptor: 0x09FE_D8F8,
  vtable: 0x0669_88C0,
  hash: 0x33E6_27DB_0671_23F6,
  name: 0xD68A_8B5A,
  bytes: 240,
  alignment_log2: 4,
  gc: 0x8000_0000_0000_0781,
};

pub const COMMAND: ManagedType = ManagedType {
  descriptor: 0x09FE_D5D8,
  vtable: 0x0669_8800,
  hash: 0x4FBA_D8C2_0ADD_A816,
  name: 0x8F05_2221,
  bytes: 16,
  alignment_log2: 3,
  gc: 0x8000_0000_0000_0081,
};

pub const NODE_VTABLE: u32 = 0x0669_78A0;
pub const BASE_ACTION_VTABLE: u32 = 0x0669_B8D0;
pub const DIRECTION_VTABLE: u32 = 0x0669_D580;
pub const EXTENDED_VTABLE: u32 = 0x0669_D560;

#[derive(Clone, Copy)]
pub struct ExtendedControls {
  pub values: [f32; 2],
  pub option: u32,
  pub flags: u8,
  pub pairs: [u64; 3],
}

/// A temporary argument record passed to 0x141C53E30 and 0x1459370B0. The two constructors
/// in 0x145E86770 and 0x145E864B0 set these fields before copying the source and controls.
#[repr(C, align(16))]
pub struct ConstructorArgs {
  source_values: u64,
  keys: [u32; 2],
  blend: f32,
  blend_limits: [f32; 2],
  source_flags: [u8; 2],
  _padding_1e: [u8; 2],
  options: [u32; 3],
  _padding_2c: [u8; 4],
  pub directions: [[f32; 4]; 2],
  values: [f32; 2],
  option: u32,
  flags: [u8; 5],
  _padding_61: [u8; 15],
  pairs: [[u32; 4]; 3],
}

impl ConstructorArgs {
  pub fn new(
    source_values: usize,
    keys: [u32; 2],
    blend: f32,
    options: [u32; 3],
    directions: [[f32; 4]; 2],
    extended: Option<ExtendedControls>,
  ) -> Self {
    let extended = extended.unwrap_or(ExtendedControls {
      values: [0.0; 2],
      option: 0,
      flags: 0,
      pairs: [0; 3],
    });
    Self {
      source_values: source_values as u64,
      keys,
      blend,
      blend_limits: [0.2, 1.0],
      source_flags: [1, 0],
      _padding_1e: [0; 2],
      options,
      _padding_2c: [0; 4],
      directions,
      values: extended.values,
      option: extended.option,
      flags: std::array::from_fn(|bit| (extended.flags >> bit) & 1),
      _padding_61: [0; 15],
      // The extended worker loads each pair and applies vshufps with immediate 4.
      pairs: extended.pairs.map(|pair| {
        let first = pair as u32;
        [first, (pair >> 32) as u32, first, first]
      }),
    }
  }

  pub fn direction_options(&self) -> [u32; 3] {
    // 0x145E868DE writes the first option at +0x118 after copying the last two to +0x110.
    [self.options[1], self.options[2], self.options[0]]
  }
}

const _: () = {
  use std::mem::offset_of;
  assert!(size_of::<ConstructorArgs>() == 160);
  assert!(offset_of!(ConstructorArgs, options) == 0x20);
  assert!(offset_of!(ConstructorArgs, directions) == 0x30);
  assert!(offset_of!(ConstructorArgs, values) == 0x50);
  assert!(offset_of!(ConstructorArgs, flags) == 0x5c);
  assert!(offset_of!(ConstructorArgs, pairs) == 0x70);
};
