//! `unsafe`: the host supplies a live object from the active script VM.

#![allow(unsafe_code)]

use std::{marker::PhantomData, sync::OnceLock};

use crate::{InvokerAlreadySet, Vector3};

/// The scalar payload of the AnimationData object in core program 0x48391B87.
#[derive(Debug, Clone, Copy)]
pub struct AnimationData {
  pub dictionary: u32,
  pub clip: u32,
  pub start_phase: f32,
  pub scalar14: f32,
  pub scalar18: f32,
  pub tag1c: u32,
  pub blend_in: f32,
  pub blend_out: f32,
  pub duration: i32,
  pub options34: u32,
  pub flags38: u64,
  pub flags40: u64,
  pub flags48: u64,
  pub float50: f32,
  pub word54: i32,
  pub position: Vector3,
  pub rotation: Vector3,
  pub context78: u32,
  pub context7c: u32,
  pub context80: u32,
  pub options84: u32,
  pub flag88: bool,
  pub flag89: bool,
  pub flag8a: bool,
}

impl Default for AnimationData {
  fn default() -> Self {
    Self {
      dictionary: 0,
      clip: 0,
      start_phase: 0.0,
      scalar14: 1.0,
      scalar18: 1.0,
      tag1c: 0,
      blend_in: 0.125,
      blend_out: 0.125,
      duration: -1,
      options34: 0,
      flags38: 0,
      flags40: 0,
      flags48: 0,
      float50: -1.0,
      word54: -1,
      position: Vector3::new(0.0, 0.0, 0.0),
      rotation: Vector3::new(0.0, 0.0, 0.0),
      context78: 0,
      context7c: 0,
      context80: 0,
      options84: 0,
      flag88: false,
      flag89: false,
      flag8a: false,
    }
  }
}

impl AnimationData {
  pub const PAYLOAD_BYTES: usize = 144;

  /// Serializes the object fields after the VM's eight-byte header.
  pub fn payload(&self) -> [u8; Self::PAYLOAD_BYTES] {
    let mut bytes = [0; Self::PAYLOAD_BYTES];
    for (offset, word) in [
      (0x08, self.dictionary),
      (0x0C, self.clip),
      (0x10, self.start_phase.to_bits()),
      (0x14, self.scalar14.to_bits()),
      (0x18, self.scalar18.to_bits()),
      (0x1C, self.tag1c),
      (0x20, self.blend_in.to_bits()),
      (0x24, self.blend_out.to_bits()),
      (0x28, self.duration as u32),
      (0x34, self.options34),
      (0x50, self.float50.to_bits()),
      (0x54, self.word54 as u32),
      (0x58, self.position.x.to_bits()),
      (0x5C, self.position.y.to_bits()),
      (0x60, self.position.z.to_bits()),
      (0x68, self.rotation.x.to_bits()),
      (0x6C, self.rotation.y.to_bits()),
      (0x70, self.rotation.z.to_bits()),
      (0x78, self.context78),
      (0x7C, self.context7c),
      (0x80, self.context80),
      (0x84, self.options84),
    ] {
      bytes[offset - 8..offset - 4].copy_from_slice(&word.to_le_bytes());
    }
    for (offset, flags) in [(0x38, self.flags38), (0x40, self.flags40), (0x48, self.flags48)] {
      bytes[offset - 8..offset].copy_from_slice(&flags.to_le_bytes());
    }
    bytes[0x80..0x83].copy_from_slice(&[self.flag88.into(), self.flag89.into(), self.flag8a.into()]);
    bytes
  }
}

/// A live AnimationData VM reference borrowed for one host scope.
pub struct AnimationObject<'scope> {
  cell: u64,
  scope: PhantomData<&'scope mut ()>,
}

impl AnimationObject<'_> {
  pub fn as_cell(&self) -> u64 {
    self.cell
  }
}

pub type AnimationDataHost = fn(&AnimationData, &mut dyn FnMut(u64));

static HOST: OnceLock<AnimationDataHost> = OnceLock::new();

/// # Safety
/// The host initializes an AnimationData VM object and keeps its reference valid through the callback.
pub unsafe fn set_animation_data_host(host: AnimationDataHost) -> Result<(), InvokerAlreadySet> {
  HOST.set(host).map_err(|_| InvokerAlreadySet)
}

pub fn with_animation_data<T>(data: &AnimationData, call: impl FnOnce(AnimationObject<'_>) -> T) -> Option<T> {
  let mut result = None;
  let mut call = Some(call);
  HOST.get()?(data, &mut |cell| {
    if cell != 0
      && let Some(call) = call.take()
    {
      result = Some(call(AnimationObject {
        cell,
        scope: PhantomData,
      }));
    }
  });
  result
}
