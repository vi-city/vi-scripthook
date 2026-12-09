//! `unsafe`: the host supplies the address of a rooted VM reference slot.

#![allow(unsafe_code)]

use std::{fmt, marker::PhantomData, sync::OnceLock};

use crate::{InvokerAlreadySet, ScriptContextSlotFlags, Vector3, types::Entity};

pub const APPLY_SCRIPT_CONTEXT_SLOT_PARAMETERS: u64 = 0x4099_BB3C_F947_ADCE;

/// The destination of a script-context GPS request.
#[derive(Debug, Clone)]
pub enum GpsDestination {
  /// Follow an entity while it resolves, falling back to the supplied position.
  Position { position: Vector3, entity: Option<Entity> },
  /// Follow a blip with the position and missing-blip options used by the game's scripts.
  Blip { blip: u32 },
  /// Use the supplied points. The native reads the final point, so the array must be nonempty.
  Points { points: Vec<Vector3>, route_option: bool },
  /// Use every point of a waypoint recording already loaded in the game.
  WaypointRecording { recording_key: u32, route_option: bool },
  /// Use the engine's assisted-movement points already cached for this waypoint recording.
  AssistedWaypointRecording { recording_key: u32, route_option: bool },
}

/// Inputs to the game's managed GpsRequest constructor. Unspecified settings use the native defaults.
#[derive(Debug, Clone)]
pub struct GpsRequest {
  pub slot: u8,
  pub destination: GpsDestination,
  pub style: Option<u32>,
  pub options: Option<u32>,
  pub flags: Option<ScriptContextSlotFlags>,
}

impl GpsRequest {
  pub const MAX_POINTS: usize = u16::MAX as usize;

  fn validate(&self) -> Result<(), GpsRequestError> {
    let finite = |point: &Vector3| [point.x, point.y, point.z].into_iter().all(f32::is_finite);
    if self.slot > 3 {
      return Err(GpsRequestError::Slot);
    }
    match &self.destination {
      GpsDestination::Position { position, .. } if !finite(position) => Err(GpsRequestError::Point),
      GpsDestination::Blip { blip } if !(1..=i32::MAX as u32).contains(blip) => Err(GpsRequestError::Blip),
      GpsDestination::Points { points, .. } if !(1..=Self::MAX_POINTS).contains(&points.len()) => {
        Err(GpsRequestError::PointCount)
      }
      GpsDestination::Points { points, .. } if !points.iter().all(finite) => Err(GpsRequestError::Point),
      GpsDestination::WaypointRecording { recording_key: 0, .. }
      | GpsDestination::AssistedWaypointRecording { recording_key: 0, .. } => Err(GpsRequestError::RecordingKey),
      _ => Ok(()),
    }
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpsRequestError {
  Slot,
  Blip,
  Point,
  PointCount,
  RecordingKey,
  RecordingUnavailable(u32),
  Unavailable,
}

impl fmt::Display for GpsRequestError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Slot => f.write_str("GPS slot must be an integer from 0 through 3"),
      Self::Blip => f.write_str("GPS blip must be a positive signed 32-bit handle"),
      Self::Point => f.write_str("GPS coordinates must be finite float32 values"),
      Self::PointCount => write!(f, "GPS route requires 1 through {} points", GpsRequest::MAX_POINTS),
      Self::RecordingKey => f.write_str("GPS recording key must be a nonzero unsigned 32-bit hash"),
      Self::RecordingUnavailable(key) => write!(f, "GPS recording {key:#010X} is unavailable or empty"),
      Self::Unavailable => f.write_str("GPS requests are unavailable on this script thread"),
    }
  }
}

impl std::error::Error for GpsRequestError {}

/// Borrow of a slot containing a live GpsRequest reference.
pub struct GpsRequestRef<'scope> {
  slot: u64,
  scope: PhantomData<&'scope mut u64>,
}

impl GpsRequestRef<'_> {
  pub fn as_cell(&self) -> u64 {
    self.slot
  }
}

pub type GpsRequestHost = fn(&GpsRequest, &mut dyn FnMut(u64)) -> Result<(), GpsRequestError>;

static HOST: OnceLock<GpsRequestHost> = OnceLock::new();

/// # Safety
/// The host passes the address of a slot containing a live GpsRequest reference and keeps the slot and its
/// object graph alive throughout the callback.
pub unsafe fn set_gps_request_host(host: GpsRequestHost) -> Result<(), InvokerAlreadySet> {
  HOST.set(host).map_err(|_| InvokerAlreadySet)
}

pub fn with_gps_request<T>(
  request: &GpsRequest,
  call: impl FnOnce(GpsRequestRef<'_>) -> T,
) -> Result<T, GpsRequestError> {
  request.validate()?;
  let mut result = None;
  let mut call = Some(call);
  HOST.get().ok_or(GpsRequestError::Unavailable)?(request, &mut |slot| {
    if slot != 0
      && let Some(call) = call.take()
    {
      result = Some(call(GpsRequestRef {
        slot,
        scope: PhantomData,
      }));
    }
  })?;
  result.ok_or(GpsRequestError::Unavailable)
}
