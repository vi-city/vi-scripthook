//! The entity resolver is a call into the game on its script thread.

#![allow(unsafe_code)]

use std::{ffi::c_void, fmt, ptr, sync::OnceLock};

use crate::types::Entity;

pub type EntityResolver = unsafe extern "win64" fn(*const u64) -> *mut c_void;

static RESOLVER: OnceLock<EntityResolver> = OnceLock::new();

/// # Safety
/// The function must accept a live two-cell Entity handle. It must return a live game Entity pointer or null,
/// including when the handle is stale or unknown. It runs only on the game's script thread.
pub unsafe fn set_entity_resolver(resolver: EntityResolver) -> Result<(), EntityResolverAlreadySet> {
  RESOLVER.set(resolver).map_err(|_| EntityResolverAlreadySet)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntityResolverAlreadySet;

impl fmt::Display for EntityResolverAlreadySet {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("the entity reference resolver is registered already")
  }
}

impl std::error::Error for EntityResolverAlreadySet {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntityResolverUnavailable;

impl fmt::Display for EntityResolverUnavailable {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("the entity reference resolver is unavailable")
  }
}

impl std::error::Error for EntityResolverUnavailable {}

/// Holds the one pointer cell read synchronously by the component natives.
pub struct EntityReference(*mut c_void);

impl EntityReference {
  pub const NULL: Self = Self(ptr::null_mut());

  /// # Safety
  /// Call on the game's script thread. Invoke the native before any operation can destroy the resolved entity.
  pub unsafe fn resolve(entity: Entity) -> Result<Self, EntityResolverUnavailable> {
    if entity.is_null() {
      return Ok(Self::NULL);
    }
    let resolver = RESOLVER.get().ok_or(EntityResolverUnavailable)?;
    // SAFETY: the caller is on the script thread and the registered resolver reads the two live handle cells.
    Ok(Self(unsafe { resolver(entity.0.as_ptr()) }))
  }

  pub fn as_ptr(&self) -> *const *mut c_void {
    ptr::from_ref(&self.0)
  }
}
