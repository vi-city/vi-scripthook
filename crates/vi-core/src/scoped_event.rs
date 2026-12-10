//! The current script's event list and category registries in build 1.0.2.1.

pub mod payload;

use std::ops::Range;

use crate::{pe::ImageView, vm::verified_rva};

pub const EVENT_NAMES: u32 = 0x0630_7790;
pub const EVENT_NAME_COUNT: u32 = 701;
pub const EVENT_LOCK: u32 = 0x0AB7_F9A0;
pub const SCRIPT_EVENTS: usize = 1208;
pub const EVENT_COUNT: usize = 148;
pub const EVENT_INDICES: usize = 152;

/// The live event pool selected by 0x1429CE0D0. The active-index map orders its fixed slots.
#[derive(Clone, Copy)]
pub struct Registry {
  pub global: u32,
  pub slots: u16,
  pub index_table: usize,
  pub event_id: usize,
}

impl Registry {
  pub fn for_category(category: u32) -> Option<Self> {
    let (global, slots, index_table) = match category {
      0 => (0x0AB7_F658, 128, 2316),
      1 => (0x09DF_7870, 900, 16212),
      2 => (0x09DF_7878, 128, 2316),
      3 => (0x09DF_7880, 4, 84),
      4 => (0x09DF_7890, 64, 1164),
      5 => (0x09DF_7898, 128, 2316),
      6 => (0x09DF_78A0, 32, 588),
      7 => (0x09DF_7888, 4, 84),
      8 => (0x0AB6_C898, 4, 84),
      _ => return None,
    };
    // 0x1455B3CC0 reads category 4's ID from its extended event header.
    let event_id = if category == 4 { 472 } else { 16 };
    Some(Self {
      global,
      slots,
      index_table,
      event_id,
    })
  }

  pub fn count_offset(self) -> usize {
    self.index_table + 2 * usize::from(self.slots)
  }

  pub fn index_offset(self, index: u16, active: u32) -> Option<usize> {
    (u32::from(index) < active && active <= u32::from(self.slots)).then_some(self.index_table + 2 * usize::from(index))
  }

  pub fn object_offset(self, slot: u16) -> Option<usize> {
    (slot < self.slots).then_some(16 + 16 * usize::from(slot))
  }
}

pub fn batch(cursor: u32, limit: u32, count: u32) -> Range<u32> {
  cursor..cursor.saturating_add(limit).min(count).max(cursor)
}

#[derive(Clone, Copy)]
pub struct PreparedList {
  category: u32,
  context: usize,
  count: u32,
}

impl PreparedList {
  pub fn new(category: u32, context: usize, count: u32) -> Option<Self> {
    let layout = Registry::for_category(category)?;
    (count <= u32::from(layout.slots)).then_some(Self {
      category,
      context,
      count,
    })
  }

  pub fn matches(self, category: u32, context: usize, count: u32) -> bool {
    self.category == category && self.context == context && self.count == count
  }
}

pub struct EventRvas {
  pub enumerate: u32,
  pub prepare: u32,
  pub active_number: u32,
  pub thread_by_number: u32,
}

const LAYOUT_CODE: &[(u32, &str)] = &[
  (
    0x00EE_5F91,
    "E8 9A BF 07 04 48 8D 88 B8 04 00 00 89 DA 49 89 F8 49 89 F1 48 83 C4 28 5B 5F 5E 41 5E E9 0D 00 00 00",
  ),
  (
    0x00EE_6000,
    "48 8D 0D 99 99 C9 09 E8 34 EB 11 FF 83 7B 08 00 44 8B 2F 0F 95 C0 45 39 E5 40 0F 92 C5",
  ),
  (
    0x00EE_6051,
    "E8 7A 80 AE 01 48 89 C1 89 F2 E8 60 DC 6C 04 89 F1 89 C2 E8 97 81 AE 01 48 8B 0B 45 39 E7 40 0F 92 C5 89 44 B9 FC",
  ),
  (
    0x029C_E0D0,
    "56 48 83 EC 20 44 39 C9 0F 86 9C 00 00 00 44 89 C8 0F B7 34 42 45 85 C0 75 20 48 8B 05 67 15 1B 08 0F B7 8C 70 0C 09 00 00 C1 E1 04",
  ),
  (0x029C_E200, "89 D0 85 C9 75 0C 89 C0 48 8D 0D 81 95 93 03 8B 04 81 C3"),
  // Preparation selects a category subscription but resets a single index list in build 1.0.2.1.
  (
    0x0103_44E0,
    "56 57 48 83 EC 28 48 8D 7C 24 24 89 CE 48 89 F9 E8 8B D9 F2 03 8B 0F E8 34 DA F2 03 48 8D 88 B8 04 00 00 89 F2",
  ),
  (
    0x0103_454A,
    "C7 86 94 00 00 00 00 00 00 00 83 FB 08 0F 87 20 01 00 00 48 8D 05 90 D9 71 05 48 63 D3 4C 8D 86 90",
  ),
  (
    0x055B_3CC0,
    "48 8D 41 10 48 81 C1 D8 01 00 00 83 FA 04 48 0F 45 C8 8B 01 C3",
  ),
];

pub fn routines(image: &ImageView<'_>) -> Option<EventRvas> {
  for &(rva, body) in LAYOUT_CODE {
    verified_rva(image, rva, body)?;
  }
  Some(EventRvas {
    enumerate: verified_rva(
      image,
      0x029C_C290,
      "56 57 48 83 EC 38 83 79 10 00 48 89 CE 78 44 48 8D 3D 3A 82 10 08 48 89 F9 E8 92 88 63 FD",
    )?,
    prepare: verified_rva(
      image,
      0x029C_C170,
      "56 57 48 83 EC 28 83 79 10 00 48 89 CE 78 30 48 8D 3D 5A 83 10 08 48 89 F9 E8 B2 89 63 FD 48 8B 06 8B 08 E8 48 83 66 FE",
    )?,
    active_number: verified_rva(
      image,
      0x04F6_1E80,
      "56 57 53 48 83 EC 30 48 8D 7C 24 2C 48 89 CE 48 89 F9 E8 69 00 00 00 8B 0F 31 DB 85 C9 74 3F",
    )?,
    thread_by_number: verified_rva(
      image,
      0x04F6_1F30,
      "56 48 83 EC 20 85 C9 75 08 31 C0 48 83 C4 20 5E C3 89 CE 48 8D 0D 2E F9 95 04",
    )?,
  })
}
