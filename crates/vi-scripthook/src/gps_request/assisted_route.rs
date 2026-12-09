//! `unsafe`: acquires the game's route cache lock.

#![allow(unsafe_code)]

use vi_core::{pe::ImageView, vm};
use vi_natives::GpsRequestError;
use vi_process::memory;

use super::has_provider_methods;
use crate::script_lock::ScriptLock;

const CAPACITY: usize = 100;
const RECORD_BYTES: usize = 0x1140;
const POINT_COUNT: usize = 0x1124;
const KEY: usize = 0x112C;
const STATUS: usize = 0x1130;
const READY: u32 = 8;
const MAX_POINTS: usize = 64;

pub(super) struct Cache {
  provider: usize,
  vtable: usize,
  methods: [(usize, usize); 2],
  table: usize,
  lock: usize,
}

impl Cache {
  pub(super) fn from_image(base: usize, image: &ImageView<'_>) -> Option<Self> {
    let rvas = vm::gps_assisted_route_routines(image)?;
    let at = |rva: u32| base + rva as usize;
    Some(Self {
      provider: at(rvas.provider),
      vtable: at(rvas.vtable),
      methods: [(0x78, at(rvas.count)), (0x80, at(rvas.point))],
      table: at(rvas.cache),
      lock: at(rvas.cache_lock),
    })
  }

  pub(super) fn points(&self, key: u32, lock_type: &ScriptLock) -> Result<Vec<[u64; 2]>, GpsRequestError> {
    let unavailable = GpsRequestError::RecordingUnavailable(key);
    let _script = lock_type.try_acquire().ok_or(unavailable)?;
    // SAFETY: 0x141FA9240 uses these lock routines on the verified route cache lock.
    let cache_lock = unsafe { lock_type.at(self.lock) };
    let _cache = cache_lock.try_acquire().ok_or(unavailable)?;
    if !has_provider_methods(self.provider, self.vtable, &self.methods) {
      return Err(unavailable);
    }
    snapshot(self.table, key, memory::read).ok_or(unavailable)
  }
}

#[derive(PartialEq, Eq)]
struct Table {
  address: usize,
  count: usize,
}

impl Table {
  fn read(at: usize, read: &mut impl FnMut(usize, &mut [u8]) -> bool) -> Option<Self> {
    let mut header = [0; 16];
    if !read(at, &mut header) {
      return None;
    }
    let capacity = word(&header, 0) as usize;
    let count = word(&header, 4) as usize;
    let address = usize::from_le_bytes(header[8..].try_into().ok()?);
    (address != 0 && address.is_multiple_of(16) && (1..=capacity).contains(&count) && capacity <= CAPACITY)
      .then_some(Self { address, count })
  }
}

fn snapshot(at: usize, key: u32, mut read: impl FnMut(usize, &mut [u8]) -> bool) -> Option<Vec<[u64; 2]>> {
  let table = Table::read(at, &mut read)?;
  let size = table.count * RECORD_BYTES;
  let mut records = Vec::new();
  records.try_reserve_exact(size).ok()?;
  records.resize(size, 0);
  if !read(table.address, &mut records) {
    return None;
  }
  let (index, record) = records
    .chunks_exact(RECORD_BYTES)
    .enumerate()
    .find(|(_, record)| word(record, KEY) == key)?;
  let mut again = [0; RECORD_BYTES];
  // The streaming unload path can rebuild the cache without this lock. Use the owned copy only if
  // both the selected record and the table identity are unchanged across the read.
  if !read(table.address.checked_add(index * RECORD_BYTES)?, &mut again)
    || again != record
    || Table::read(at, &mut read) != Some(table)
  {
    return None;
  }
  decode(record)
}

fn word(bytes: &[u8], offset: usize) -> u32 {
  u32::from_le_bytes(
    bytes[offset..offset + 4]
      .try_into()
      .expect("four bytes in the checked layout"),
  )
}

fn decode(record: &[u8]) -> Option<Vec<[u64; 2]>> {
  let count = word(record, POINT_COUNT) as usize;
  if word(record, STATUS) != READY || !(1..=MAX_POINTS).contains(&count) {
    return None;
  }
  (0..count)
    .map(|index| {
      let point = 0x20 + index * 64;
      let [x, y, z, w] = [0, 4, 8, 12].map(|offset| word(record, point + offset));
      if [x, y, z].into_iter().map(f32::from_bits).all(f32::is_finite) {
        Some([u64::from(x) | (u64::from(y) << 32), u64::from(z) | (u64::from(w) << 32)])
      } else {
        None
      }
    })
    .collect()
}

#[cfg(test)]
mod tests {
  use super::{KEY, POINT_COUNT, READY, RECORD_BYTES, STATUS, snapshot};

  const HEADER: usize = 0x10;
  const RECORD: usize = 0x100;
  const RECORDING: u32 = 7;

  fn record() -> [u8; RECORD_BYTES] {
    let mut bytes = [0; RECORD_BYTES];
    bytes[POINT_COUNT..POINT_COUNT + 4].copy_from_slice(&2u32.to_le_bytes());
    bytes[KEY..KEY + 4].copy_from_slice(&RECORDING.to_le_bytes());
    bytes[STATUS..STATUS + 4].copy_from_slice(&READY.to_le_bytes());
    bytes[0x20..0x24].copy_from_slice(&1.0f32.to_le_bytes());
    bytes[0x2C..0x30].copy_from_slice(&14.0f32.to_le_bytes());
    bytes[0x64..0x68].copy_from_slice(&2.0f32.to_le_bytes());
    bytes
  }

  fn capture(original: &[u8; RECORD_BYTES], next: &[u8; RECORD_BYTES], next_address: usize) -> Option<Vec<[u64; 2]>> {
    let mut first_record = true;
    let mut address = RECORD;
    snapshot(HEADER, RECORDING, |at, bytes| {
      match at {
        HEADER => {
          bytes[..4].copy_from_slice(&100u32.to_le_bytes());
          bytes[4..8].copy_from_slice(&1u32.to_le_bytes());
          bytes[8..16].copy_from_slice(&address.to_le_bytes());
        }
        RECORD if first_record => {
          bytes.copy_from_slice(original);
          first_record = false;
        }
        RECORD => {
          bytes.copy_from_slice(next);
          address = next_address;
        }
        _ => return false,
      }
      true
    })
  }

  #[test]
  fn copies_the_published_points_and_all_four_lanes() {
    let record = record();
    let points = capture(&record, &record, RECORD).expect("published record");
    assert_eq!(
      points,
      [
        [u64::from(1.0f32.to_bits()), u64::from(14.0f32.to_bits()) << 32],
        [u64::from(2.0f32.to_bits()) << 32, 0],
      ],
    );
  }

  #[test]
  fn refuses_changed_unpublished_or_oversized_routes() {
    let valid = record();
    let mut updated = valid;
    updated[0x64..0x68].copy_from_slice(&3.0f32.to_le_bytes());
    assert!(capture(&valid, &updated, RECORD).is_none());
    assert!(capture(&valid, &valid, RECORD + RECORD_BYTES).is_none());
    updated[STATUS..STATUS + 4].fill(0);
    assert!(capture(&updated, &updated, RECORD).is_none());
    updated[STATUS..STATUS + 4].copy_from_slice(&READY.to_le_bytes());
    updated[POINT_COUNT..POINT_COUNT + 4].copy_from_slice(&65u32.to_le_bytes());
    assert!(capture(&updated, &updated, RECORD).is_none());
    updated[POINT_COUNT..POINT_COUNT + 4].fill(0);
    assert!(capture(&updated, &updated, RECORD).is_none());
  }
}
