//! Uses only verified event serializers while the script, event and managed-object scopes are held.

#![allow(unsafe_code)]

use std::{mem, sync::OnceLock};

use vi_core::{
  pe::ImageView,
  scoped_event::payload::{self, Layout, ReferenceKind, Writer},
  vm,
};
use vi_natives::scoped_event::{self as api, DispatchResult, EventPayload, EventReference, ReadError, ReferenceValue};
use vi_process::memory;

use super::{EventList, Events, pointer, read, with_event_list};

type Serialize = unsafe extern "win64" fn(usize, *mut u8, u32) -> i32;

#[repr(align(16))]
struct Output([u8; payload::MAX_BYTES]);

static WRITERS: OnceLock<Vec<Writer>> = OnceLock::new();

pub(super) fn register(image: &ImageView<'_>, handler: Option<u32>) {
  if payload::dispatch_rva(image).is_none_or(|verified| Some(verified) != handler)
    || !vm::supports_native_stack_roots(image)
  {
    tracing::warn!("scoped event serializers are unavailable on this image");
    return;
  }
  let writers = payload::verified_writers(image);
  if writers.is_empty() || WRITERS.set(writers).is_err() {
    return;
  }
  if let Err(error) = api::set_dispatcher(dispatch) {
    tracing::warn!(%error, "scoped event dispatcher registration rejected");
  }
}

fn dispatch(category: u32, index: u32) -> Result<DispatchResult, ReadError> {
  with_event_list(category, |events, list| {
    if index >= list.count {
      return Ok(DispatchResult {
        status: 5,
        payload: None,
      });
    }
    let object = list.pool(events.base)?.object(index)?;
    let layout = event_layout(category, events, list, object)?;
    let target = serializer(events, object, layout).ok_or(ReadError::UnsupportedPayload)?;
    crate::native_scope::with_native_roots(|| serialize(events, object, target, layout))
      .ok_or(ReadError::Unavailable)?
  })
}

fn event_layout(category: u32, events: &Events, list: &EventList, object: usize) -> Result<Layout, ReadError> {
  let id = list.event_id(object)?;
  let hash = events.event_hash(category, id).ok_or(ReadError::StaleList)?;
  payload::layout(category, id, hash).ok_or(ReadError::UnsupportedPayload)
}

fn serializer(events: &Events, object: usize, layout: Layout) -> Option<Serialize> {
  let target = pointer(pointer(object)?.checked_add(payload::WRITER_SLOT)?)?;
  let rva = u32::try_from(target.checked_sub(events.base)?).ok()?;
  let writers = WRITERS.get()?;
  let index = writers.binary_search_by_key(&rva, |writer| writer.rva).ok()?;
  if !writers[index].matches(layout) {
    return None;
  }
  // SAFETY: this is the event's vtable slot +0x38 and its verified build-specific writer.
  Some(unsafe { mem::transmute::<usize, Serialize>(target) })
}

fn serialize(events: &Events, object: usize, target: Serialize, layout: Layout) -> Result<DispatchResult, ReadError> {
  let mut buffer = Output([0; payload::MAX_BYTES]);
  let bytes = buffer
    .0
    .get_mut(..usize::from(layout.bytes))
    .ok_or(ReadError::UnsupportedPayload)?;
  // Text events pop a message. Snapshot the same ring slot and hold its reentrant lock through the call.
  let queue = if layout
    .reference
    .is_some_and(|reference| reference.kind == ReferenceKind::Text)
  {
    Some(pointer(events.base + payload::TEXT_QUEUE as usize).ok_or(ReadError::InvalidPayload)?)
  } else {
    None
  };
  // SAFETY: the verified queue pop locks this instance of the same reentrant lock type at +176.
  let lock = queue.map(|queue| unsafe { events.registry.at(queue + 176) });
  let _text_lock = lock
    .as_ref()
    .map(|lock| lock.try_acquire().ok_or(ReadError::Unavailable))
    .transpose()?;
  let text = queue
    .map(|queue| next_text(queue).ok_or(ReadError::InvalidPayload))
    .transpose()?;
  // SAFETY: both event locks and the native read scope are held. The writer's byte count was checked.
  let status = unsafe { target(object, bytes.as_mut_ptr(), u32::from(layout.bytes)) };
  let payload = (status == 0)
    .then(|| copy_payload(events.base, bytes, layout, text))
    .transpose()?;
  Ok(DispatchResult { status, payload })
}

fn copy_payload(
  base: usize,
  bytes: &mut [u8],
  layout: Layout,
  text: Option<String>,
) -> Result<EventPayload, ReadError> {
  let reference = layout
    .reference
    .map(|reference| {
      let slot = bytes
        .get_mut(reference.offset..reference.offset + 8)
        .ok_or(ReadError::InvalidPayload)?;
      let object = usize::from_le_bytes(slot.try_into().map_err(|_| ReadError::InvalidPayload)?);
      slot.fill(0);
      let value = if object == 0 {
        None
      } else {
        Some(match reference.kind {
          ReferenceKind::Text => ReferenceValue::Text(text.ok_or(ReadError::InvalidPayload)?),
          ReferenceKind::Array32 => ReferenceValue::Dwords(copy_array(base, object, 0x0ABC_4288, u32::from_le_bytes)?),
          ReferenceKind::Array64 => ReferenceValue::Qwords(copy_array(base, object, 0x0ABC_4420, u64::from_le_bytes)?),
        })
      };
      Ok(EventReference {
        offset: reference.offset,
        value,
      })
    })
    .transpose()?;
  Ok(EventPayload {
    bytes: bytes.to_vec(),
    reference,
  })
}

fn copy_array<T, const N: usize>(
  base: usize,
  object: usize,
  descriptor: usize,
  value: fn([u8; N]) -> T,
) -> Result<Vec<T>, ReadError> {
  let header = read(object).ok_or(ReadError::InvalidPayload)?;
  let size = payload::array_span(&header, N, base + descriptor).ok_or(ReadError::InvalidPayload)?;
  let bytes = read_bytes(object.checked_add(header.len()).ok_or(ReadError::InvalidPayload)?, size)
    .ok_or(ReadError::InvalidPayload)?;
  Ok(bytes.as_chunks::<N>().0.iter().copied().map(value).collect())
}

fn next_text(queue: usize) -> Option<String> {
  // 0x141FEB900 advances the eight-slot ring, then copies the selected atString before formatting it.
  let head = u32::from_le_bytes(read(queue.checked_add(164)?)?);
  let count = u32::from_le_bytes(read(queue.checked_add(168)?)?);
  if head >= 8 || !(1..=8).contains(&count) {
    return None;
  }
  let slot: [u8; 16] = read(queue.checked_add(32 + 16 * ((head + 1) % 8) as usize)?)?;
  let text = if slot[15] & 0x80 != 0 {
    slot
      .get(..usize::from(slot[15] & 0x7F))
      .filter(|bytes| bytes.len() <= 14)?
      .to_vec()
  } else {
    let len = usize::from(u16::from_le_bytes(slot[8..10].try_into().ok()?));
    let capacity = usize::from(u16::from_le_bytes(slot[10..12].try_into().ok()?));
    if len == 0 {
      Vec::new()
    } else if len < capacity {
      read_bytes(usize::from_le_bytes(slot[..8].try_into().ok()?), len)?
    } else {
      return None;
    }
  };
  Some(String::from_utf8_lossy(text.split(|byte| *byte == 0).next()?).into_owned())
}

fn read_bytes(address: usize, len: usize) -> Option<Vec<u8>> {
  if len == 0 {
    return Some(Vec::new());
  }
  if !memory::is_readable(address, len) {
    return None;
  }
  let mut bytes = Vec::new();
  bytes.try_reserve_exact(len).ok()?;
  bytes.resize(len, 0);
  memory::read(address, &mut bytes).then_some(bytes)
}
