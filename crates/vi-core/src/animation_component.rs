//! The entry arrays and native owner projection used by the animation component, build 1.0.2.1.

use std::mem::{offset_of, size_of};

use crate::{pe::ImageView, vm::verified_rva};

pub const VECTOR_HANDLER: u32 = 0x0318_2AB0;
pub const FLOAT_PAIR_HANDLER: u32 = 0x0318_2A60;
pub const VECTOR_WORKER: u32 = 0x04E5_8610;
pub const FLOAT_PAIR_WORKER: u32 = 0x0318_2B00;
pub const FIND_COMPONENT: u32 = 0x04E5_86E0;
pub const ENTITY_OWNER_OFFSET: usize = 40;
pub const LIVE_LIMITS: u32 = 0x08FC_3178;
pub const LIVE_BLOCK_COUNTS: u32 = 0x08FC_3188;
pub const LIVE_POOL: u32 = 0x08FC_3168;

// 0x144E586D0 remaps a script channel to the pool's order. 0x1459EFAA6 installs
// the corresponding capacities and numbers of 32-entry blocks.
const CHANNELS: [u8; 4] = [0, 3, 2, 1];
pub const LIMITS: [u32; 4] = [64, 64, 96, 32];
pub const BLOCK_COUNTS: [u8; 4] = [2, 2, 3, 1];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryError {
  Channel(u8),
  Index { channel: u8, index: u8 },
  NonFinite,
}

#[derive(Debug, Clone, Copy, PartialEq)]
#[repr(C, align(16))]
pub struct PackedEntry {
  lanes: [f32; 4],
  index: u8,
  channel: u8,
  padding: [u8; 14],
}

impl PackedEntry {
  pub fn vector(index: u8, channel: u8, lanes: [f32; 4]) -> Result<Self, EntryError> {
    let Some(&pool_channel) = CHANNELS.get(usize::from(channel)) else {
      return Err(EntryError::Channel(channel));
    };
    if u32::from(index) >= LIMITS[usize::from(pool_channel)] {
      return Err(EntryError::Index { channel, index });
    }
    if lanes.iter().any(|value| !value.is_finite()) {
      return Err(EntryError::NonFinite);
    }
    Ok(Self {
      lanes,
      index,
      channel,
      padding: [0; 14],
    })
  }

  pub fn float_pair(index: u8, channel: u8, [x, y]: [f32; 2]) -> Result<Self, EntryError> {
    Self::vector(index, channel, [x, y, 0.0, 0.0])
  }

  pub fn lanes(self) -> [f32; 4] {
    self.lanes
  }

  pub fn index(self) -> u8 {
    self.index
  }

  pub fn channel(self) -> u8 {
    self.channel
  }
}

const _: () = {
  assert!(size_of::<PackedEntry>() == 32);
  assert!(offset_of!(PackedEntry, index) == 16);
  assert!(offset_of!(PackedEntry, channel) == 17);
};

const CODE: &[(u32, &str)] = &[
  (
    0x0318_2AB0,
    "48 83 EC 38 83 79 10 00 78 26 48 8B 01 48 8D 54 24 20 C5 F8 10 40 08 C5 F8 29 02 48 8B 00 48 8B 00 48 8B 48 28 E8 36 5B CD 01 90 48 83 C4 38",
  ),
  (
    0x0318_2A60,
    "48 83 EC 38 83 79 10 00 78 26 48 8B 01 48 8D 54 24 20 C5 F8 10 40 08 C5 F8 29 02 48 8B 00 48 8B 00 48 8B 48 28 E8 76 00 00 00 90 48 83 C4 38",
  ),
  (
    0x03C2_4B80,
    "48 83 EC 38 48 8B 01 48 8B 49 08 48 89 44 24 28 48 89 4C 24 30 48 85 C0 74 2A 48 8D 4C 24 28 E8 CC B5 72 FC 48 85 C0 74 1B 48 8B 48 28 48 85 C9 74 12 48 83 C1 18 BA 11 00 00 00 48 83 C4 38 E9 0C BA 44 01 31 C0 48 83 C4 38",
  ),
  (
    0x04E5_8610,
    "41 57 41 56 56 57 53 48 83 EC 30 48 89 D6 E8 BD 00 00 00 48 85 C0 74 57 4C 8B 36 4D 85 F6 74 4F 83 7E 08 00 74 49 48 89 C7 49 83 C6 11 45 31 FF 48 8D 5C 24 20 66 66 2E 0F 1F 84 00 00 00 00 00 C4 C1 78 28 46 EF 45 0F B6 0E 48 89 F9 49 89 D8 C5 F8 29 44 24 20 41 0F B6 56 FF E8 20 00 00 00 8B 46 08 49",
  ),
  (
    0x0318_2B00,
    "41 57 41 56 56 57 53 48 83 EC 30 48 89 D6 E8 CD 5B CD 01 48 85 C0 74 50 4C 8B 36 4D 85 F6 74 48 83 7E 08 00 74 42 48 89 C7 49 83 C6 11 45 31 FF 48 8D 5C 24 20 C4 C1 7B 10 46 EF 45 8A 0E 48 89 F9 49 89 D8 C5 F8 C6 C0 04 C5 F8 29 44 24 20 41 0F B6 56 FF E8 67 8B 5C 00 8B 46 08 49 FF C7 49 83 C6 20 49 39 C7 72",
  ),
  (0x04E5_86E0, "48 83 C1 18 BA 12 00 00 00 E9 E2 7E 21 00"),
  (0x04E5_86D0, "0F B6 C1 48 8D 0D 24 83 6A 01 0F B6 04 08 C3"),
  (
    0x059E_FAA6,
    "C5 F8 28 05 B2 35 78 00 48 89 05 BB 36 5D 03 C5 F8 11 05 BB 36 5D 03 C7 05 C1 36 5D 03 02 02 03 01 48 81 C4 B8 02",
  ),
  (
    0x04DA_B240,
    "56 57 48 83 EC 38 41 83 78 0C 00 74 3F 0F B6 C2 89 CE 48 8D 15 CF 7E 21 04 39 74 82 50 76 2D 89 F0 4C 89 CF 83 E6 1F C1 E8 05 41 8B",
  ),
  (
    0x04DA_AF60,
    "56 57 48 83 EC 38 41 83 78 0C 00 74 3F 0F B6 C2 89 CE 48 8D 15 AF 81 21 04 39 74 82 50 76 2D 89 F0 4C 89 CF 83 E6 1F C1 E8 05 41 8B",
  ),
  (
    0x0507_05D0,
    "48 8B 41 10 41 B8 01 00 00 00 C4 42 E9 F7 C0 48 C1 E8 1F 41 85 C0 74 21 44 8B 41 04 4D 85 C0 74 18 48 8B 49 08 45 31 C9 4A 8B 04 C9 39 50 10 74 0A 49 FF C1 4D 39 C8 75 EF 31 C0 C3",
  ),
  (
    0x04DA_B040,
    "41 56 56 57 53 48 83 EC 28 83 79 0C 00 74 0A 48 83 C4 28 5B 5F 5E 41 5E C3 48 89 CF 48 8D 0D CD 80 21 04 89 D6 E8 D6 9A 25 FB 48 8D 05 B7 80 21 04 89 F1 8A 44 01 60 48 8B 0D EA 80 21 04 48 8B 51 20 0F B6 D8 48 39 DA 72 5C 84 C0 74 58 45 31",
  ),
];

pub fn supported(image: &ImageView<'_>) -> bool {
  let limits = LIMITS.map(u32::to_le_bytes).concat();
  image.slice(0x0617_3060, limits.len()) == Some(limits.as_slice())
    && image.slice(0x0650_09FE, CHANNELS.len()) == Some(CHANNELS.as_slice())
    && CODE.iter().all(|&(rva, body)| verified_rva(image, rva, body).is_some())
}
