//! Reads the active script and its event registry while holding both native locks.

#![allow(unsafe_code)]

use std::{mem, sync::OnceLock};

use vi_core::{
  pe::ImageView,
  scoped_event::{self, EVENT_COUNT, EVENT_INDICES, Registry, SCRIPT_EVENTS},
  vm,
};
use vi_natives::scoped_event::{self as api, EventTypes, ReadError};
use vi_process::memory;

use crate::script_lock::ScriptLock;

type ActiveNumber = unsafe extern "win64" fn(&mut u32);
type ThreadByNumber = unsafe extern "win64" fn(u32) -> usize;

struct Events {
  base: usize,
  scripts: ScriptLock,
  registry: ScriptLock,
  active: ActiveNumber,
  thread: ThreadByNumber,
}

static EVENTS: OnceLock<Events> = OnceLock::new();

pub(crate) fn register(base: usize, image: &ImageView<'_>, handler: Option<u32>) {
  let Some(events) = Events::from_image(base, image, handler) else {
    tracing::warn!("scoped event lookup is unavailable on this image");
    return;
  };
  if EVENTS.set(events).is_err() {
    tracing::warn!("scoped event lookup was registered already");
    return;
  }
  if let Err(error) = api::set_reader(read_types) {
    tracing::warn!(%error, "scoped event reader registration rejected");
  }
}

impl Events {
  fn from_image(base: usize, image: &ImageView<'_>, handler: Option<u32>) -> Option<Self> {
    let rvas = scoped_event::routines(image).filter(|rvas| Some(rvas.enumerate) == handler)?;
    let (try_lock, unlock) = vm::script_lock_routines(image)?;
    // SAFETY: the enumerator verifies both locks, the active thread selector and its number lookup.
    Some(unsafe {
      Self {
        base,
        scripts: ScriptLock::new(
          base + vm::SCRIPT_LOCK as usize,
          base + try_lock as usize,
          base + unlock as usize,
        ),
        registry: ScriptLock::new(
          base + scoped_event::EVENT_LOCK as usize,
          base + try_lock as usize,
          base + unlock as usize,
        ),
        active: mem::transmute::<usize, ActiveNumber>(base + rvas.active_number as usize),
        thread: mem::transmute::<usize, ThreadByNumber>(base + rvas.thread_by_number as usize),
      }
    })
  }

  fn context(&self) -> Option<usize> {
    let mut number = 0;
    // SAFETY: the tick has the game's TLS, and the caller holds the script lock. The selector writes one DWORD.
    unsafe { (self.active)(&mut number) };
    // SAFETY: the selector yielded a thread number in the same script scope as the enumeration native.
    let thread = unsafe { (self.thread)(number) };
    (thread != 0).then(|| thread + SCRIPT_EVENTS)
  }

  fn event_hash(&self, category: u32, layout: Registry, object: usize) -> Option<u32> {
    let id = read(object.checked_add(layout.event_id)?).map(u32::from_le_bytes)?;
    if category != 0 {
      return Some(id);
    }
    if id >= scoped_event::EVENT_NAME_COUNT {
      return None;
    }
    read(self.base + scoped_event::EVENT_NAMES as usize + 4 * id as usize).map(u32::from_le_bytes)
  }
}

fn read_types(category: u32, cursor: u32, capacity: u32) -> Result<EventTypes, ReadError> {
  let layout = Registry::for_category(category).ok_or(ReadError::InvalidCategory)?;
  let events = EVENTS.get().ok_or(ReadError::Unavailable)?;
  let _script = events.scripts.try_acquire().ok_or(ReadError::Unavailable)?;
  let context = events.context().ok_or(ReadError::Unavailable)?;
  let _registry = events.registry.try_acquire().ok_or(ReadError::Unavailable)?;
  let count = read(context + EVENT_COUNT)
    .map(u32::from_le_bytes)
    .ok_or(ReadError::StaleList)?;
  if count > u32::from(layout.slots) {
    return Err(ReadError::StaleList);
  }
  let range = scoped_event::batch(cursor, capacity, count);
  let mut result = EventTypes {
    has_more: range.end < count,
    cursor: range.end,
    hashes: Vec::with_capacity(range.len()),
  };
  if range.is_empty() {
    return Ok(result);
  }
  let global = pointer(events.base + layout.global as usize).ok_or(ReadError::StaleList)?;
  let indices = pointer(context + EVENT_INDICES).ok_or(ReadError::StaleList)?;
  let active = read(global.checked_add(layout.count_offset()).ok_or(ReadError::StaleList)?)
    .map(u32::from_le_bytes)
    .ok_or(ReadError::StaleList)?;
  for index in range {
    let object = event_object(layout, global, indices, index, active).ok_or(ReadError::StaleList)?;
    result.hashes.push(
      events
        .event_hash(category, layout, object)
        .ok_or(ReadError::StaleList)?,
    );
  }
  Ok(result)
}

fn event_object(layout: Registry, registry: usize, indices: usize, index: u32, active: u32) -> Option<usize> {
  let index = u16::from_le_bytes(read(indices.checked_add(2 * index as usize)?)?);
  let slot = u16::from_le_bytes(read(registry.checked_add(layout.index_offset(index, active)?)?)?);
  pointer(registry.checked_add(layout.object_offset(slot)?)?)
}

fn pointer(address: usize) -> Option<usize> {
  read(address).map(usize::from_le_bytes).filter(|address| *address != 0)
}

fn read<const N: usize>(address: usize) -> Option<[u8; N]> {
  let mut bytes = [0; N];
  memory::read(address, &mut bytes).then_some(bytes)
}
