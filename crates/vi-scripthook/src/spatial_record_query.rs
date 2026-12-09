//! `unsafe`: checks the active volume pool and calls the game's volume resolver under its script lock.

#![allow(unsafe_code)]

use std::{mem, sync::OnceLock};

use vi_core::{pe::ImageView, vm};
use vi_natives::{SpatialRecordQuery, SpatialVolumeError};

use crate::script_lock::ScriptLock;

type FindVolume = unsafe extern "win64" fn(u32) -> *const u8;

struct Pool {
  lock: ScriptLock,
  address: usize,
  find: FindVolume,
}

static POOL: OnceLock<Pool> = OnceLock::new();

impl Pool {
  fn from_image(base: usize, image: &ImageView<'_>, handler: Option<u32>) -> Option<Self> {
    let rvas = vm::spatial_query_volumes(image).filter(|rvas| Some(rvas.handler) == handler)?;
    let (try_lock, unlock) = vm::script_lock_routines(image)?;
    // SAFETY: the image verified the script lock, volume pool ABI, and the lookup that this binder uses.
    Some(unsafe {
      Self {
        lock: ScriptLock::new(
          base + vm::SCRIPT_LOCK as usize,
          base + try_lock as usize,
          base + unlock as usize,
        ),
        address: base + rvas.pool as usize,
        find: mem::transmute::<usize, FindVolume>(base + rvas.lookup as usize),
      }
    })
  }
}

pub(crate) fn register(base: usize, image: &ImageView<'_>, handler: Option<u32>) {
  let Some(pool) = Pool::from_image(base, image, handler) else {
    tracing::warn!("spatial query volume filters are unavailable on this image");
    return;
  };
  if POOL.set(pool).is_err() {
    tracing::warn!("the spatial query volume pool was registered already");
    return;
  }
  // SAFETY: the callback runs inside the same reentrant lock as the native and only after checking each ID.
  if let Err(error) = unsafe { vi_natives::set_spatial_volume_scope(with_volumes) } {
    tracing::warn!(%error, "the spatial query volume scope was rejected");
  }
}

fn with_volumes(query: &SpatialRecordQuery, call: &mut dyn FnMut()) -> Result<(), SpatialVolumeError> {
  let state = POOL.get().ok_or(SpatialVolumeError::Unavailable)?;
  let _guard = state.lock.try_acquire().ok_or(SpatialVolumeError::Unavailable)?;
  // SAFETY: the verified pool global is live and the callback holds the binder's script lock.
  let pool = unsafe { (state.address as *const *const u8).read() };
  if pool.is_null() {
    return Err(SpatialVolumeError::Unavailable);
  }
  // SAFETY: build 1.0.2.1 constructor 0x141895E90 stores the volume pool's slot capacity at +12.
  let capacity = unsafe { pool.add(12).cast::<u32>().read() };
  for handle in query.volumes() {
    let id = u32::try_from(handle.0[0]).map_err(|_| SpatialVolumeError::InvalidHandle(handle))?;
    // SAFETY: the lock keeps the pool live, and lookup uses only the in-bounds slot selected by the ID.
    if id >> 8 >= capacity || unsafe { (state.find)(id) }.is_null() {
      return Err(SpatialVolumeError::InvalidHandle(handle));
    }
  }
  call();
  Ok(())
}
