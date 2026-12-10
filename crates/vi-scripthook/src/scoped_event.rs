//! Reads the active script and its event registry while holding both native locks.

#![allow(unsafe_code)]

mod payload;

use std::{cell::Cell, mem, sync::OnceLock};

use vi_core::{
  pe::ImageView,
  scoped_event::{self, EVENT_COUNT, EVENT_INDICES, PreparedList, Registry, SCRIPT_EVENTS},
  vm,
};
use vi_natives::scoped_event::{self as api, EventTypes, ReadError};
use vi_process::memory;

use crate::script_lock::ScriptLock;

type ActiveNumber = unsafe extern "win64" fn(&mut u32);
type ThreadByNumber = unsafe extern "win64" fn(u32) -> usize;

struct Events {
  base: usize,
  image_size: u32,
  scripts: ScriptLock,
  registry: ScriptLock,
  active: ActiveNumber,
  thread: ThreadByNumber,
}

static EVENTS: OnceLock<Events> = OnceLock::new();

thread_local! {
  static PREPARED: Cell<Option<PreparedList>> = const { Cell::new(None) };
}

pub(crate) fn register(
  base: usize,
  image: &ImageView<'_>,
  list_handlers: [Option<u32>; 2],
  dispatch: Option<u32>,
  enqueue: Option<u32>,
  network_event: Option<u32>,
) {
  let Some(events) = Events::from_image(base, image, list_handlers) else {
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
  payload::register(image, dispatch);
  payload::register_enqueue(base, image, enqueue);
  payload::register_network_event(base, image, network_event);
}

impl Events {
  fn from_image(base: usize, image: &ImageView<'_>, [enumerate, prepare]: [Option<u32>; 2]) -> Option<Self> {
    let rvas = scoped_event::routines(image)
      .filter(|rvas| Some(rvas.enumerate) == enumerate && Some(rvas.prepare) == prepare)?;
    let (try_lock, unlock) = vm::script_lock_routines(image)?;
    // SAFETY: the enumerator verifies both locks, the active thread selector and its number lookup.
    Some(unsafe {
      Self {
        base,
        image_size: image.headers().size_of_image,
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

  fn image_rva(&self, address: usize) -> Option<u32> {
    let rva = u32::try_from(address.checked_sub(self.base)?).ok()?;
    (rva < self.image_size).then_some(rva)
  }

  fn context(&self) -> Option<usize> {
    let mut number = 0;
    // SAFETY: the tick has the game's TLS, and the caller holds the script lock. The selector writes one DWORD.
    unsafe { (self.active)(&mut number) };
    // SAFETY: the selector yielded a thread number in the same script scope as the enumeration native.
    let thread = unsafe { (self.thread)(number) };
    (thread != 0).then(|| thread + SCRIPT_EVENTS)
  }

  fn event_hash(&self, category: u32, id: u32) -> Option<u32> {
    if category != 0 {
      return Some(id);
    }
    if id >= scoped_event::EVENT_NAME_COUNT {
      return None;
    }
    read(self.base + scoped_event::EVENT_NAMES as usize + 4 * id as usize).map(u32::from_le_bytes)
  }
}

pub(crate) fn reset_prepared_list() {
  PREPARED.set(None);
}

pub(crate) fn note_prepared_list(args: &[u64], ret: &[u64]) {
  reset_prepared_list();
  let ([category], [count]) = (args, ret) else { return };
  let Ok(count) = u32::try_from(*count) else { return };
  let Some(events) = EVENTS.get() else { return };
  let Some(_script) = events.scripts.try_acquire() else {
    return;
  };
  let Some(context) = events.context() else { return };
  PREPARED.set(PreparedList::new(*category as u32, context, count));
}

struct EventList {
  layout: Registry,
  count: u32,
  context: usize,
}

struct EventPool {
  layout: Registry,
  registry: usize,
  indices: usize,
  active: u32,
}

impl EventPool {
  fn object(&self, index: u32) -> Result<usize, ReadError> {
    event_object(self.layout, self.registry, self.indices, index, self.active).ok_or(ReadError::StaleList)
  }
}

impl EventList {
  fn pool(&self, base: usize) -> Result<EventPool, ReadError> {
    let layout = self.layout;
    let registry = pointer(base + layout.global as usize).ok_or(ReadError::StaleList)?;
    let indices = pointer(self.context + EVENT_INDICES).ok_or(ReadError::StaleList)?;
    let active = read(
      registry
        .checked_add(layout.count_offset())
        .ok_or(ReadError::StaleList)?,
    )
    .map(u32::from_le_bytes)
    .ok_or(ReadError::StaleList)?;
    Ok(EventPool {
      layout,
      registry,
      indices,
      active,
    })
  }

  fn event_id(&self, object: usize) -> Result<u32, ReadError> {
    read(object.checked_add(self.layout.event_id).ok_or(ReadError::StaleList)?)
      .map(u32::from_le_bytes)
      .ok_or(ReadError::StaleList)
  }
}

fn with_event_list<T>(
  category: u32,
  f: impl FnOnce(&Events, &EventList) -> Result<T, ReadError>,
) -> Result<T, ReadError> {
  let layout = Registry::for_category(category).ok_or(ReadError::InvalidCategory)?;
  let events = EVENTS.get().ok_or(ReadError::Unavailable)?;
  let _script = events.scripts.try_acquire().ok_or(ReadError::Unavailable)?;
  let context = events.context().ok_or(ReadError::Unavailable)?;
  let _registry = events.registry.try_acquire().ok_or(ReadError::Unavailable)?;
  let count = read(context + EVENT_COUNT)
    .map(u32::from_le_bytes)
    .ok_or(ReadError::StaleList)?;
  if !PREPARED
    .get()
    .is_some_and(|list| list.matches(category, context, count))
  {
    return Err(ReadError::StaleList);
  }
  f(events, &EventList { layout, count, context })
}

fn read_types(category: u32, cursor: u32, capacity: u32) -> Result<EventTypes, ReadError> {
  with_event_list(category, |events, list| list.types(events, category, cursor, capacity))
}

impl EventList {
  fn types(&self, events: &Events, category: u32, cursor: u32, capacity: u32) -> Result<EventTypes, ReadError> {
    let count = self.count;
    let range = scoped_event::batch(cursor, capacity, count);
    let mut result = EventTypes {
      has_more: range.end < count,
      cursor: range.end,
      hashes: Vec::with_capacity(range.len()),
    };
    if range.is_empty() {
      return Ok(result);
    }
    let pool = self.pool(events.base)?;
    for index in range {
      let object = pool.object(index)?;
      let id = self.event_id(object)?;
      result
        .hashes
        .push(events.event_hash(category, id).ok_or(ReadError::StaleList)?);
    }
    Ok(result)
  }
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
