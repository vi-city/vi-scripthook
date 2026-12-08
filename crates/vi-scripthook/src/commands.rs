//! The native commands the scripthook itself calls, by hash, until wrappers are generated from the native catalog.
//!
//! Cell counts follow the catalog's entries for build 1.0.2.1, each checked against the handler's code.
//!
//! `unsafe` because every call runs a function of the game through a pointer.

#![allow(unsafe_code)]

use std::{fmt, mem};

use vi_core::call::{self, EntityRef, Handler, Vector3};

pub const PLAYER_PED_ID: u64 = 0x6471_F11F_F69D_8A77;
const GET_FRAME_COUNT: u64 = 0x030E_FF3E_8820_56A7;
const GET_CLOCK_HOURS: u64 = 0x3D4E_6E66_37D3_0DF7;
const GET_CLOCK_MINUTES: u64 = 0x47DC_2440_B1E9_DDCE;
const GET_CLOCK_SECONDS: u64 = 0x9D4A_0F7F_49EF_E541;
const GET_ENTITY_COORDS: u64 = 0x6C66_0BB2_5792_A0F9;

/// A command the scripthook needs has no handler in this game image.
#[derive(Debug, PartialEq, Eq)]
pub struct MissingCommand {
  name: &'static str,
  hash: u64,
}

impl fmt::Display for MissingCommand {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "the game has no handler for {} ({:#018X})", self.name, self.hash)
  }
}

impl std::error::Error for MissingCommand {}

/// The game's time of day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clock {
  pub hours: i32,
  pub minutes: i32,
  pub seconds: i32,
}

/// The handlers of those commands in the running game.
///
/// Every command here has the safety contract of [`call::call`], and one more condition: it must be called on a
/// thread of the game that is running a script, as the game's own calls are.
pub struct Commands {
  frame_count: Handler,
  clock: [Handler; 3],
  player_ped_id: Handler,
  entity_coords: Handler,
}

impl Commands {
  /// Looks every command up with `address`, which gives the address of the handler for a hash.
  ///
  /// # Safety
  ///
  /// Each address must be that of the game's handler for the hash, or of a trampoline that runs it.
  pub unsafe fn resolve(address: impl Fn(u64) -> Option<usize>) -> Result<Self, MissingCommand> {
    let handler = |name, hash| {
      let address = address(hash).ok_or(MissingCommand { name, hash })?;
      // SAFETY: the caller vouches that this is the address of a handler.
      Ok(unsafe { mem::transmute::<usize, Handler>(address) })
    };
    Ok(Self {
      frame_count: handler("GET_FRAME_COUNT", GET_FRAME_COUNT)?,
      clock: [
        handler("GET_CLOCK_HOURS", GET_CLOCK_HOURS)?,
        handler("GET_CLOCK_MINUTES", GET_CLOCK_MINUTES)?,
        handler("GET_CLOCK_SECONDS", GET_CLOCK_SECONDS)?,
      ],
      player_ped_id: handler("PLAYER_PED_ID", PLAYER_PED_ID)?,
      entity_coords: handler("GET_ENTITY_COORDS", GET_ENTITY_COORDS)?,
    })
  }

  /// The handler of `PLAYER_PED_ID` itself, for passing a caller's own context on to it.
  pub fn player_ped_id_handler(&self) -> Handler {
    self.player_ped_id
  }

  /// The number of the frame the game is on.
  ///
  /// # Safety
  ///
  /// See [`Commands`].
  pub unsafe fn frame_count(&self) -> i32 {
    // SAFETY: no argument cells and one result cell; the rest is the caller's.
    unsafe { int(self.frame_count) }
  }

  /// # Safety
  ///
  /// See [`Commands`].
  pub unsafe fn clock(&self) -> Clock {
    // SAFETY: each of the three takes no argument cells and returns one; the rest is the caller's.
    let [hours, minutes, seconds] = self.clock.map(|handler| unsafe { int(handler) });
    Clock {
      hours,
      minutes,
      seconds,
    }
  }

  /// The ped the player controls: a null reference while there is none.
  ///
  /// # Safety
  ///
  /// See [`Commands`].
  pub unsafe fn player_ped(&self) -> EntityRef {
    let mut ret = [0u64; 2];
    // SAFETY: no argument cells and the two result cells of an entity reference; the rest is the caller's.
    unsafe { call::call(self.player_ped_id, &mut [], &mut ret) };
    EntityRef(ret)
  }

  /// Where an entity is in the world.
  ///
  /// # Safety
  ///
  /// See [`Commands`].
  pub unsafe fn entity_coords(&self, entity: EntityRef) -> Vector3 {
    // The reference, then the flag game scripts pass as true for a living entity.
    let mut args = [entity.0[0], entity.0[1], 1];
    let mut ret = [0u64; 2];
    // SAFETY: three argument cells and the two result cells of a vector; the rest is the caller's.
    unsafe { call::call(self.entity_coords, &mut args, &mut ret) };
    Vector3::from_cells(ret)
  }
}

/// Calls a command that takes nothing and returns an integer.
///
/// # Safety
///
/// As [`call::call`], for a handler with no argument cells and one result cell.
unsafe fn int(handler: Handler) -> i32 {
  let mut ret = [0u64];
  // SAFETY: the caller vouches for the handler and its cell counts.
  unsafe { call::call(handler, &mut [], &mut ret) };
  // An integer result is the low half of its cell.
  ret[0] as i32
}
