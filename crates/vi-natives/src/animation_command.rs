use std::{fmt, sync::OnceLock};

pub use vi_core::animation_command::{ExtendedControls, is_scalar_slot};

use crate::Vector3;

pub const CREATE_SOURCE: u64 = 0x6E04_B883_D77C_49A1;
pub const CREATE_DIRECTION: u64 = 0xE977_B07D_E268_D581;
pub const CREATE_EXTENDED: u64 = 0xE977_B07B_E268_D581;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SourceSetting {
  /// Slot 9 takes two floats and writes the source's angle.
  AngleFromDirection([f32; 2]),
  /// Slot 32 normalizes a vector.
  Direction(Vector3),
  /// A scalar setter in the source's verified VM interface.
  Scalar { slot: u8, value: f32 },
}

#[derive(Debug, Clone, Copy)]
pub struct DirectionCommand {
  pub mode: u32,
  pub keys: [u32; 2],
  pub blend: f32,
  pub options: [u32; 3],
  pub directions: [Vector3; 2],
  pub enabled: bool,
}

pub trait SourceRoot: Send + Sync {
  fn is_valid(&self) -> bool;
  fn command(&self, args: DirectionCommand, extended: Option<ExtendedControls>) -> Result<AnimationCommand, Error>;
}

pub trait CommandRoot: Send + Sync {
  fn is_valid(&self) -> bool;
}

pub struct AnimationCommandSource(Box<dyn SourceRoot>);
pub struct AnimationCommand(Box<dyn CommandRoot>);

impl AnimationCommand {
  pub fn new(root: impl CommandRoot + 'static) -> Self {
    Self(Box::new(root))
  }

  pub fn is_valid(&self) -> bool {
    self.0.is_valid()
  }
}

impl AnimationCommandSource {
  pub fn new(root: impl SourceRoot + 'static) -> Self {
    Self(Box::new(root))
  }

  pub fn is_valid(&self) -> bool {
    self.0.is_valid()
  }

  pub fn command(&self, args: DirectionCommand, extended: Option<ExtendedControls>) -> Result<AnimationCommand, Error> {
    if !args.blend.is_finite() || !args.directions.into_iter().all(normalizable) {
      return Err(Error::InvalidInput);
    }
    if extended.is_some_and(|ex| ex.flags > 31 || ex.values.iter().any(|value| !value.is_finite())) {
      return Err(Error::InvalidInput);
    }
    self.0.command(args, extended)
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
  InvalidInput,
  Unavailable,
  InvalidObject,
  Allocation,
  RootUnavailable,
}

impl fmt::Display for Error {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(match self {
      Self::InvalidInput => "An animation command value is outside its supported range",
      Self::Unavailable => "Animation commands are unavailable on this script thread",
      Self::InvalidObject => "The VM returned a different animation command type",
      Self::Allocation => "The game could not allocate an animation command object",
      Self::RootUnavailable => "The VM could not hold the animation command object",
    })
  }
}

impl std::error::Error for Error {}

pub type MakeSource = fn(&[SourceSetting]) -> Result<AnimationCommandSource, Error>;

static MAKE_SOURCE: OnceLock<MakeSource> = OnceLock::new();

pub fn set_source_maker(make: MakeSource) -> Result<(), crate::InvokerAlreadySet> {
  MAKE_SOURCE.set(make).map_err(|_| crate::InvokerAlreadySet)
}

pub fn create_source(settings: &[SourceSetting]) -> Result<AnimationCommandSource, Error> {
  if !settings.iter().copied().all(|setting| match setting {
    SourceSetting::AngleFromDirection([x, y]) => x.is_finite() && y.is_finite(),
    SourceSetting::Direction(vector) => normalizable(vector),
    SourceSetting::Scalar { slot, value } => is_scalar_slot(slot) && value.is_finite(),
  }) {
    return Err(Error::InvalidInput);
  }
  MAKE_SOURCE.get().ok_or(Error::Unavailable)?(settings)
}

fn normalizable(vector: Vector3) -> bool {
  let Vector3 { x, y, z, .. } = vector;
  (x * x + y * y + z * z).is_finite()
}
