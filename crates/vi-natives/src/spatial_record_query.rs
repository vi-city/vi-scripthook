//! `unsafe`: the registered host guarantees each volume can be resolved throughout invocation.

#![allow(unsafe_code)]

use std::{fmt, sync::OnceLock};

use crate::{InvokerAlreadySet, PreparedInputRecord, Vector3, Vector4, records::pair, types::VolumeHandle};

pub const SUBMIT_SPATIAL_RECORD_QUERY: u64 = 0x4194_D894_41A3_EFEF;

#[derive(Debug, Clone, Copy)]
pub struct SpatialVolumeRequirement {
  pub volume: VolumeHandle,
  pub flag8: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct SpatialVolumePreference {
  pub requirement: SpatialVolumeRequirement,
  pub weight: f32,
}

#[derive(Debug)]
pub struct SpatialRecordQuery {
  pub position: Vector3,
  pub direction: Vector4,
  pub reference_position: Vector3,
  pub radius: f32,
  pub max_results: u16,
  pub search_flags: u8,
  pub filter_flags: u16,
  pub distance_weight: f32,
  pub heading_tolerance_degrees: f32,
  pub flag112: bool,
  pub scalar116: f32,
  pub options120: [bool; 4],
  pub category_flags_a: u16,
  pub category_flags_b: u16,
  pub tag_flags_a: u64,
  pub tag_flags_b: u64,
  pub trait_flags_a: u32,
  pub trait_flags_b: u32,
  pub extra_flags_a: u32,
  pub extra_flags_b: u32,
  pub location_key: u64,
  pub scalar176: f32,
  pub flag180: bool,
  pub flag181: bool,
  pub volume_requirements: Vec<SpatialVolumeRequirement>,
  pub volume_preferences: Vec<SpatialVolumePreference>,
}

impl SpatialRecordQuery {
  /// Core program 0x48391B87, query initializer 0x00EE3B in build 1.0.2.1.
  pub fn around(position: Vector3) -> Self {
    Self {
      position,
      direction: Vector4 {
        x: -1.0,
        y: 10.0,
        z: 100.0,
        w: 5.0,
      },
      reference_position: Vector3::new(0.0, 0.0, 0.0),
      radius: 100.0,
      max_results: 100,
      search_flags: 1,
      filter_flags: 0,
      distance_weight: 0.0,
      heading_tolerance_degrees: 180.0,
      flag112: false,
      scalar116: -1.0,
      options120: [true, false, false, false],
      category_flags_a: 0xDFFF,
      category_flags_b: 0,
      tag_flags_a: 0,
      tag_flags_b: 0x0000_0004_0008_0058,
      trait_flags_a: 0,
      trait_flags_b: 0,
      extra_flags_a: 0,
      extra_flags_b: 0x700,
      location_key: 0,
      scalar176: 0.0,
      flag180: true,
      flag181: true,
      volume_requirements: Vec::new(),
      volume_preferences: Vec::new(),
    }
  }

  pub fn prepare(&self) -> PreparedInputRecord<'static> {
    // 0x1415A8D30 loads aligned vectors and reads the count, stride, and elements of both array views.
    let [xy, zw] = self.position.to_cells();
    let [direction_xy, direction_zw] = self.direction.to_cells();
    let [reference_xy, reference_zw] = self.reference_position.to_cells();
    PreparedInputRecord::plain([
      u64::from(u32::MAX),
      0,
      xy,
      zw,
      pair(u32::from(self.search_flags), self.radius.to_bits()),
      pair(u32::from(self.max_results), u32::from(self.filter_flags)),
      direction_xy,
      direction_zw,
      pair(self.distance_weight.to_bits(), self.heading_tolerance_degrees.to_bits()),
      0,
      reference_xy,
      reference_zw,
      0,
      0,
      pair(u32::from(self.flag112), self.scalar116.to_bits()),
      pair(
        u32::from_le_bytes(self.options120.map(u8::from)),
        u32::from(self.category_flags_a),
      ),
      u64::from(self.category_flags_b),
      self.tag_flags_a,
      self.tag_flags_b,
      pair(self.trait_flags_a, self.trait_flags_b),
      pair(self.extra_flags_a, self.extra_flags_b),
      self.location_key,
      pair(
        self.scalar176.to_bits(),
        u32::from(self.flag180) | (u32::from(self.flag181) << 8),
      ),
      0,
    ])
    .with_arrays([
      (
        12,
        volume_array(self.volume_requirements.iter().map(SpatialVolumeRequirement::words)),
      ),
      (
        13,
        volume_array(self.volume_preferences.iter().map(SpatialVolumePreference::words)),
      ),
    ])
  }

  pub fn volumes(&self) -> impl Iterator<Item = VolumeHandle> + '_ {
    self
      .volume_requirements
      .iter()
      .map(|filter| filter.volume)
      .chain(self.volume_preferences.iter().map(|filter| filter.requirement.volume))
  }
}

impl SpatialVolumeRequirement {
  fn words(&self) -> [u32; 3] {
    // 0x1415A8D30 destroys the source volume if the ownership bit at +0 is set. These filters borrow it.
    [0, self.volume.0[0] as u32, u32::from(self.flag8)]
  }
}

impl SpatialVolumePreference {
  fn words(&self) -> [u32; 4] {
    let [owned, handle, flag] = self.requirement.words();
    [owned, handle, flag, self.weight.to_bits()]
  }
}

fn volume_array<const WORDS: usize>(filters: impl ExactSizeIterator<Item = [u32; WORDS]>) -> Option<Box<[u64]>> {
  let count = filters.len();
  if count == 0 {
    return None;
  }
  let mut array = vec![0; 5 + (count * WORDS).div_ceil(2)];
  array[1] = count as u64;
  array[2] = (WORDS * size_of::<u32>()) as u64;
  for (index, word) in filters.flatten().enumerate() {
    array[5 + index / 2] |= u64::from(word) << (32 * (index % 2));
  }
  Some(array.into_boxed_slice())
}

pub type SpatialVolumeScope = fn(&SpatialRecordQuery, &mut dyn FnMut()) -> Result<(), SpatialVolumeError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpatialVolumeError {
  Unavailable,
  InvalidHandle(VolumeHandle),
}

impl fmt::Display for SpatialVolumeError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Unavailable => f.write_str("Spatial record volume filters are unavailable on this script thread"),
      Self::InvalidHandle(handle) => write!(f, "Invalid spatial record volume handle {:016X}", handle.0[0]),
    }
  }
}

impl std::error::Error for SpatialVolumeError {}

static SCOPE: OnceLock<SpatialVolumeScope> = OnceLock::new();

/// # Safety
/// The host must validate every borrowed volume and keep it resolvable through the callback. If validation
/// fails, it must return an error without invoking the callback.
pub unsafe fn set_spatial_volume_scope(scope: SpatialVolumeScope) -> Result<(), InvokerAlreadySet> {
  SCOPE.set(scope).map_err(|_| InvokerAlreadySet)
}

pub fn with_spatial_volumes<T>(query: &SpatialRecordQuery, call: impl FnOnce() -> T) -> Result<T, SpatialVolumeError> {
  if query.volumes().next().is_none() {
    return Ok(call());
  }
  let scope = SCOPE.get().ok_or(SpatialVolumeError::Unavailable)?;
  let mut call = Some(call);
  let mut result = None;
  scope(query, &mut || {
    if let Some(call) = call.take() {
      result = Some(call());
    }
  })?;
  result.ok_or(SpatialVolumeError::Unavailable)
}
