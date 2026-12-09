//! Reads real game UI field owners and transfers a checked VM reference to the original notification queue.

#![allow(unsafe_code)]

use std::{mem, sync::OnceLock};

use vi_core::{
  pe::ImageView,
  script_field::{
    self as abi, ActivityField, FieldIdentity, FieldUpdate, LivestreamField, ObjectLayout, Registry,
    ScriptNotification, SharedProvider, TooltipCard, UiFieldById, UiListMode, UiNotification,
  },
};
use vi_natives::script_field::{self as api, SubmitError};
use vi_process::memory;

use crate::{
  managed::{self, Held},
  native_scope,
};

type Manager = unsafe extern "win64" fn() -> usize;
type Thread = unsafe extern "win64" fn() -> u64;
type Find = unsafe extern "win64" fn(usize, &mut [u32; 2], usize, &u32, u32);
type FindKeyed = unsafe extern "win64" fn(usize, &mut [u32; 2], &u32, usize, u32);
type Publish = unsafe extern "win64" fn(usize, &[u32; 2], &u64);
type Enqueue = unsafe extern "win64" fn(usize, &mut ScriptNotification);
type DispatchUi = unsafe extern "win64" fn(usize, &mut UiNotification);
type DispatchScriptId = unsafe extern "win64" fn(usize, &FieldIdentity);
type DispatchUiId = unsafe extern "win64" fn(usize, &mut UiFieldById);

struct IdentityDispatch {
  script: DispatchScriptId,
  ui: DispatchUiId,
}

struct Sink {
  base: usize,
  manager: Manager,
  thread: Thread,
  find: Find,
  find_keyed: Option<FindKeyed>,
  publish: Publish,
  enqueue: Enqueue,
  dispatch_ui: Option<DispatchUi>,
}

static SINK: OnceLock<Sink> = OnceLock::new();
static BY_ID: OnceLock<IdentityDispatch> = OnceLock::new();

pub(crate) fn register(base: usize, image: &ImageView<'_>, handlers: [Option<u32>; 5]) {
  let [script, provider, ui, ui_mode2, keyed] = handlers;
  if [script, provider] != [Some(abi::HANDLER), Some(abi::PROVIDER_BINDER)] || !abi::supported(image) {
    tracing::warn!("registered script field notifications are unavailable on this image");
    return;
  }
  let dispatch_ui = checked_ui_dispatch(base, image, [ui, ui_mode2]);
  let find_keyed = checked_keyed_lookup(base, image, keyed);
  // SAFETY: the executable body's instructions, registry layouts, and dispatch callsites were checked above.
  let sink = unsafe { Sink::from_verified(base, dispatch_ui, find_keyed) };
  if SINK.set(sink).is_err() {
    tracing::warn!("script field notification sink is already registered");
    return;
  }
  install_submitters(dispatch_ui.is_some(), find_keyed.is_some());
  register_identity_dispatch(base, image);
}

fn register_identity_dispatch(base: usize, image: &ImageView<'_>) {
  if !abi::identity_supported(image, base as u64) {
    tracing::warn!("field notifications by identity are unavailable on this image");
    return;
  }
  // SAFETY: both dispatchers were verified, including the queue readers and relevant vtable slots.
  let dispatch = unsafe {
    IdentityDispatch {
      script: mem::transmute::<usize, DispatchScriptId>(base + abi::SCRIPT_BY_ID as usize),
      ui: mem::transmute::<usize, DispatchUiId>(base + abi::UI_DISPATCH as usize),
    }
  };
  if BY_ID.set(dispatch).is_ok()
    && let Err(error) = api::set_field_id_submitter(submit_by_id)
  {
    tracing::warn!(%error, "field identity notification host registration rejected");
  }
}

fn install_submitters(ui_available: bool, keyed_available: bool) {
  if let Err(error) = api::set_submitter(submit) {
    tracing::warn!(%error, "script field notification host registration rejected");
  }
  if ui_available && let Err(error) = api::set_tooltip_submitter(submit_tooltip) {
    tracing::warn!(%error, "UI field notification host registration rejected");
  }
  if keyed_available && let Err(error) = api::set_livestream_submitter(submit_livestream) {
    tracing::warn!(%error, "keyed script field notification host registration rejected");
  }
}

fn checked_ui_dispatch(base: usize, image: &ImageView<'_>, handlers: [Option<u32>; 2]) -> Option<DispatchUi> {
  if handlers != abi::UI_HANDLERS.map(Some) || !abi::ui_supported(image) {
    tracing::warn!("UI field notifications are unavailable on this image");
    return None;
  }
  // SAFETY: both workers resolve to the verified UI dispatcher and agree with the packet layout.
  Some(unsafe { mem::transmute::<usize, DispatchUi>(base + abi::UI_DISPATCH as usize) })
}

fn checked_keyed_lookup(base: usize, image: &ImageView<'_>, handler: Option<u32>) -> Option<FindKeyed> {
  if handler != Some(abi::KEYED_HANDLER) || !abi::keyed_supported(image) {
    tracing::warn!("keyed script field notifications are unavailable on this image");
    return None;
  }
  // SAFETY: the keyed worker and caller both match the fingerprint for this signature.
  Some(unsafe { mem::transmute::<usize, FindKeyed>(base + abi::KEYED_FIND as usize) })
}

impl Sink {
  /// # Safety
  /// The image at `base` is live and matches the script notification fingerprints in `abi`.
  unsafe fn from_verified(base: usize, dispatch_ui: Option<DispatchUi>, find_keyed: Option<FindKeyed>) -> Self {
    let at = |rva| base + rva as usize;
    // SAFETY: the image and the calling conventions of all functions were verified by the caller.
    unsafe {
      Self {
        base,
        manager: mem::transmute::<usize, Manager>(at(abi::MANAGER)),
        thread: mem::transmute::<usize, Thread>(at(abi::THREAD)),
        find: mem::transmute::<usize, Find>(at(abi::FIND_REGISTERED_FIELD)),
        find_keyed,
        publish: mem::transmute::<usize, Publish>(at(abi::PUBLISH_FIELD)),
        enqueue: mem::transmute::<usize, Enqueue>(at(abi::SCRIPT_QUEUE)),
        dispatch_ui,
      }
    }
  }

  fn provider(&self, manager: usize, key: u32) -> Result<SharedProvider, SubmitError> {
    let registered = lookup(self.base + abi::PROVIDERS as usize, key, abi::provider_hash(key))?;
    let subscribed = lookup(offset(manager, abi::SUBSCRIBERS_OFFSET)?, key, key)?;
    if registered != subscribed {
      return Err(SubmitError::MissingProvider);
    }
    let SharedProvider { value, control } = registered;
    if word(value, abi::PROVIDER_KEY_OFFSET) != Some(key)
      || address(value, 0) != Some(self.base + abi::PROVIDER_VTABLE as usize)
      || address(control, 0) != Some(self.base + abi::PROVIDER_CONTROL_VTABLE as usize)
      || read(offset(control, 8)?)
        .map(i32::from_le_bytes)
        .is_none_or(|count| count <= 0)
    {
      return Err(SubmitError::MissingProvider);
    }
    Ok(registered)
  }

  fn checked_owner(&self, manager: usize, key: u32, layout: &ObjectLayout) -> Result<usize, SubmitError> {
    let provider = self.provider(manager, key)?;
    let handle = word(provider.value, abi::PROVIDER_HANDLE_OFFSET).ok_or(SubmitError::MissingProvider)?;
    let object = managed::registered_owner(handle).ok_or(SubmitError::MissingProvider)?;
    if !matches_layout(object, layout) {
      return Err(SubmitError::UnsupportedProvider);
    }
    if self.provider(manager, key)? != provider || word(provider.value, abi::PROVIDER_HANDLE_OFFSET) != Some(handle) {
      return Err(SubmitError::MissingProvider);
    }
    Ok(object)
  }

  fn active_manager(&self) -> Result<usize, SubmitError> {
    // SAFETY: resolves the verified current-manager slot and does not retain memory from the caller.
    let manager = unsafe { (self.manager)() };
    if manager == 0 || read(offset(manager, abi::MANAGER_ACTIVE_OFFSET)?) != Some([1]) {
      return Err(SubmitError::Unavailable);
    }
    Ok(manager)
  }

  fn submit(&self, provider_key: u32, field: ActivityField) -> Result<(), SubmitError> {
    let manager = self.active_manager()?;
    let owner = self.checked_owner(manager, provider_key, &abi::ACTIVITY_LAYOUT)?;
    self.notify(manager, owner, (field.payload_offset(), 1), None)
  }

  fn submit_livestream(&self, provider_key: u32, field: LivestreamField) -> Result<(), SubmitError> {
    self.find_keyed.ok_or(SubmitError::Unavailable)?;
    let manager = self.active_manager()?;
    let owner = self.checked_owner(manager, provider_key, &abi::LIVESTREAM_LAYOUT)?;
    self.notify(manager, owner, field.payload_span(), Some(provider_key))
  }

  fn notify(
    &self,
    manager: usize,
    owner: usize,
    (payload_offset, width): (usize, usize),
    key: Option<u32>,
  ) -> Result<(), SubmitError> {
    let address = offset(owner, 8 + payload_offset)?;
    if !memory::is_readable(address, width) {
      return Err(SubmitError::MissingProvider);
    }
    // SAFETY: this is the original script native's thread check. It reads the current engine thread's TLS.
    let current = unsafe { (self.thread)() };
    if read(offset(manager, abi::MANAGER_THREAD_OFFSET)?).map(u64::from_le_bytes) == Some(current) {
      self.notify_current(manager, address, key)
    } else {
      self.notify_queued(manager, owner, payload_offset, key)
    }
  }

  fn submit_tooltip(&self, provider_key: u32, mode: UiListMode, card: TooltipCard) -> Result<(), SubmitError> {
    let dispatch = self.dispatch_ui.ok_or(SubmitError::Unavailable)?;
    let manager = self.active_manager()?;
    let owner = self.checked_owner(manager, provider_key, &abi::TOOLTIP_LAYOUT)?;
    let list = address(owner, 8 + mode.payload_offset(card)).ok_or(SubmitError::MissingList)?;
    if !matches_layout(list, &abi::LIST_LAYOUT) {
      return Err(SubmitError::MissingList);
    }
    let held = Held::queued_field(owner).ok_or(SubmitError::HandlesExhausted)?;
    let mut packet = UiNotification::new(self.base, held.token(), mode, card);
    // SAFETY: the checked provider owns this list field and the VM holds the owner. The verified manager
    // consumes the packet synchronously or moves it into its queue, clearing the transferred handle.
    unsafe { dispatch(manager, &mut packet) };
    if packet.handle == 0 {
      mem::forget(held);
    }
    Ok(())
  }

  fn notify_current(&self, manager: usize, field: usize, key: Option<u32>) -> Result<(), SubmitError> {
    let mut subscription = [0; 2];
    if let Some(key) = key {
      let find = self.find_keyed.ok_or(SubmitError::Unavailable)?;
      // SAFETY: the field lies in the verified live provider and this is the sink thread, as in 0x1456B6C20.
      unsafe { find(manager, &mut subscription, &key, field, abi::SCRIPT_MODE) };
    } else {
      // SAFETY: the live owner and field range are verified under native roots, as in 0x141B1A5A0.
      unsafe { (self.find)(manager, &mut subscription, field, &abi::DEFAULT_KEY, abi::SCRIPT_MODE) };
    }
    if subscription.contains(&0) {
      return Err(SubmitError::MissingSubscription);
    }
    // SAFETY: lookup returned a matching subscription on the manager thread. Its native publisher takes zero
    // for the unused value cell, just as 0x141B1A5A0 does.
    unsafe { (self.publish)(manager, &subscription, &0) };
    Ok(())
  }

  fn notify_queued(
    &self,
    manager: usize,
    owner: usize,
    payload_offset: usize,
    key: Option<u32>,
  ) -> Result<(), SubmitError> {
    let held = Held::queued_field(owner).ok_or(SubmitError::HandlesExhausted)?;
    let mut packet = ScriptNotification::new(self.base, held.token(), key, payload_offset);
    // SAFETY: this is the managed variant of the original queue entry, with a checked kind-0 handle to the
    // registered owner and an offset within its payload. The queue takes the handle only if it moves the entry.
    unsafe { (self.enqueue)(offset(manager, abi::SCRIPT_QUEUE_OFFSET)?, &mut packet) };
    if packet.handle != 0 {
      return Err(SubmitError::QueueUnavailable);
    }
    mem::forget(held);
    Ok(())
  }
}

fn offset(address: usize, bytes: usize) -> Result<usize, SubmitError> {
  address.checked_add(bytes).ok_or(SubmitError::Unavailable)
}

fn read<const N: usize>(address: usize) -> Option<[u8; N]> {
  let mut data = [0; N];
  memory::read(address, &mut data).then_some(data)
}

fn word(address: usize, displacement: usize) -> Option<u32> {
  read(address.checked_add(displacement)?).map(u32::from_le_bytes)
}

fn address(address: usize, displacement: usize) -> Option<usize> {
  read(address.checked_add(displacement)?)
    .map(usize::from_le_bytes)
    .filter(|&address| address != 0)
}

fn matches_layout(object: usize, layout: &ObjectLayout) -> bool {
  let Some(descriptor) = address(object, 0) else {
    return false;
  };
  let read_at = |displacement| descriptor.checked_add(displacement);
  read_at(8).and_then(read).map(u64::from_le_bytes) == Some(layout.gc)
    && read_at(16).and_then(read).map(u64::from_le_bytes) == Some(layout.hash)
    && word(descriptor, 24) == Some(layout.name)
    && read_at(0x70).and_then(read).map(u16::from_le_bytes) == Some(layout.bytes)
}

fn lookup(at: usize, key: u32, hash: u32) -> Result<SharedProvider, SubmitError> {
  let header = read(at).ok_or(SubmitError::Unavailable)?;
  let registry = Registry::from_header(header).map_err(|_| SubmitError::Unavailable)?;
  let found = registry
    .find(key, hash, |at, out| memory::read(at, out))
    .map_err(|_| SubmitError::Unavailable)?;
  if read(at) != Some(header) {
    return Err(SubmitError::Unavailable);
  }
  found.ok_or(SubmitError::MissingProvider)
}

fn submit(provider_key: u32, field: ActivityField) -> Result<(), SubmitError> {
  let sink = SINK.get().ok_or(SubmitError::Unavailable)?;
  native_scope::with_native_roots(|| sink.submit(provider_key, field)).ok_or(SubmitError::Unavailable)?
}

fn submit_tooltip(provider_key: u32, mode: UiListMode, card: TooltipCard) -> Result<(), SubmitError> {
  let sink = SINK.get().ok_or(SubmitError::Unavailable)?;
  native_scope::with_native_roots(|| sink.submit_tooltip(provider_key, mode, card)).ok_or(SubmitError::Unavailable)?
}

fn submit_livestream(provider_key: u32, field: LivestreamField) -> Result<(), SubmitError> {
  let sink = SINK.get().ok_or(SubmitError::Unavailable)?;
  native_scope::with_native_roots(|| sink.submit_livestream(provider_key, field)).ok_or(SubmitError::Unavailable)?
}

fn submit_by_id(field: FieldIdentity, update: FieldUpdate) -> Result<(), SubmitError> {
  let sink = SINK.get().ok_or(SubmitError::Unavailable)?;
  let dispatch = BY_ID.get().ok_or(SubmitError::Unavailable)?;
  native_scope::with_native_roots(|| {
    let manager = sink.active_manager()?;
    match update {
      FieldUpdate::Value => {
        // SAFETY: the engine resolves both hashes in its live subscriber registry and copies them if queued.
        unsafe { (dispatch.script)(manager, &field) };
      }
      FieldUpdate::List(mode) => {
        let mut packet = UiFieldById::new(sink.base, field, mode);
        // SAFETY: this packet contains a mode and subscriber hashes. The engine resolves the current field.
        unsafe { (dispatch.ui)(manager, &mut packet) };
      }
    }
    Ok(())
  })
  .ok_or(SubmitError::Unavailable)?
}
