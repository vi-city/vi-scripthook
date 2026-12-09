//! Resolves an entity's native animation component and calls the game's synchronous array writers.

#![allow(unsafe_code)]

use std::{ffi::c_void, mem, sync::OnceLock};

use vi_core::{animation_component as abi, pe::ImageView, vm};
use vi_natives::{
  EntityReference,
  animation_component::{self as api, ApplyError, Kind, PackedEntry},
  types::Entity,
};
use vi_process::memory;

use crate::native_scope;

#[repr(C)]
struct EntryView {
  entries: *const PackedEntry,
  count: u32,
  padding: u32,
}

type FindComponent = unsafe extern "win64" fn(usize) -> usize;
type Apply = unsafe extern "win64" fn(usize, &EntryView);

struct Writers {
  base: usize,
  find: FindComponent,
  vector: Apply,
  float_pair: Apply,
}

static WRITERS: OnceLock<Writers> = OnceLock::new();

pub(crate) fn register(base: usize, image: &ImageView<'_>, handlers: [Option<u32>; 2]) {
  if handlers != [Some(abi::VECTOR_HANDLER), Some(abi::FLOAT_PAIR_HANDLER)]
    || !abi::supported(image)
    || vm::entity_resolver(image).is_err()
  {
    tracing::warn!("animation component array writes are unavailable on this image");
    return;
  }
  // SAFETY: the entity projection, component lookup, and both writers match the verified executable.
  let writers = unsafe {
    Writers {
      base,
      find: mem::transmute::<usize, FindComponent>(base + abi::FIND_COMPONENT as usize),
      vector: mem::transmute::<usize, Apply>(base + abi::VECTOR_WORKER as usize),
      float_pair: mem::transmute::<usize, Apply>(base + abi::FLOAT_PAIR_WORKER as usize),
    }
  };
  if WRITERS.set(writers).is_ok()
    && let Err(error) = api::set_entry_writer(apply)
  {
    tracing::warn!(%error, "animation component writer registration rejected");
  }
}

impl Writers {
  fn installed(&self) -> bool {
    let limits = read::<16>(self.base + abi::LIVE_LIMITS as usize);
    let blocks = read(self.base + abi::LIVE_BLOCK_COUNTS as usize);
    let pool = read(self.base + abi::LIVE_POOL as usize).map(usize::from_le_bytes);
    limits.is_some_and(|raw| {
      raw
        .chunks_exact(4)
        .zip(abi::LIMITS)
        .all(|(value, limit)| value == limit.to_le_bytes())
    }) && blocks == Some(abi::BLOCK_COUNTS)
      && pool.is_some_and(|pool| pool != 0)
  }

  fn owner(&self, handle: Entity) -> Result<usize, ApplyError> {
    // SAFETY: the active tick runs on the VM's script thread. The resolved address is used synchronously.
    let entity = unsafe { EntityReference::resolve(handle) }.map_err(|_| ApplyError::Unavailable)?;
    // SAFETY: EntityReference owns this pointer cell for the duration of this call.
    let entity = unsafe { entity.as_ptr().read() };
    let owner = read_owner(entity).ok_or(ApplyError::MissingComponent)?;
    if !memory::is_readable(owner, 48) {
      return Err(ApplyError::MissingComponent);
    }
    // SAFETY: 0x143C24B80 takes the same entity projection for component 17. The verified lookup
    // at 0x144E586E0 takes that component container and selects type 18.
    let component = unsafe { (self.find)(owner) };
    if component == 0 || !memory::is_readable(component, 557) {
      return Err(ApplyError::MissingComponent);
    }
    Ok(owner)
  }

  fn write(&self, entity: Entity, kind: Kind, entries: &[PackedEntry]) -> Result<(), ApplyError> {
    if !self.installed() {
      return Err(ApplyError::Unavailable);
    }
    let owner = self.owner(entity)?;
    let view = EntryView {
      entries: entries.as_ptr(),
      count: u32::try_from(entries.len()).map_err(|_| ApplyError::EntryCount)?,
      padding: 0,
    };
    let writer = match kind {
      Kind::Vector => self.vector,
      Kind::FloatPair => self.float_pair,
    };
    // SAFETY: the owner belongs to the live entity, the component type and pool layout have been checked,
    // and the worker synchronously reads the 16-byte-aligned entries from this bounded view.
    unsafe { writer(owner, &view) };
    Ok(())
  }
}

fn read_owner(entity: *mut c_void) -> Option<usize> {
  let address = (entity as usize).checked_add(abi::ENTITY_OWNER_OFFSET)?;
  read(address).map(usize::from_le_bytes).filter(|&owner| owner != 0)
}

fn apply(entity: Entity, kind: Kind, entries: &[PackedEntry]) -> Result<(), ApplyError> {
  if !native_scope::in_tick() {
    return Err(ApplyError::Unavailable);
  }
  WRITERS
    .get()
    .ok_or(ApplyError::Unavailable)?
    .write(entity, kind, entries)
}

fn read<const N: usize>(address: usize) -> Option<[u8; N]> {
  let mut data = [0; N];
  memory::read(address, &mut data).then_some(data)
}
