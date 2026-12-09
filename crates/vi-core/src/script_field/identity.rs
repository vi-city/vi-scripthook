use std::{mem::offset_of, num::NonZeroU32};

use super::{UiListMode, ui_supported};
use crate::{pe::ImageView, vm::verified_rva};

pub const SCRIPT_BY_ID: u32 = 0x0078_7A70;
const SCRIPT_BY_ID_VTABLE: u32 = 0x061A_F450;
const UI_BY_ID_VTABLE: u32 = 0x0631_5970;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(C)]
pub struct FieldIdentity {
  provider: NonZeroU32,
  field: NonZeroU32,
}

impl FieldIdentity {
  // The engine stores up to 48 hashes in its property path, including the provider.
  pub const MAX_PATH: usize = 47;

  pub const fn new(provider: NonZeroU32, field: NonZeroU32) -> Self {
    Self { provider, field }
  }

  pub fn from_path(provider: NonZeroU32, path: &[NonZeroU32]) -> Option<Self> {
    let last = path.last()?;
    if path.len() > Self::MAX_PATH {
      return None;
    }
    // 0x1403877D0 seeds 0x144DD1920 with the final component and hashes signed bytes.
    let mut hash = last.get();
    for byte in path.iter().flat_map(|part| part.get().to_le_bytes()) {
      hash = hash.wrapping_add((byte as i8 as i32) as u32).wrapping_mul(1025);
      hash ^= hash >> 6;
    }
    hash = hash.wrapping_mul(9);
    hash = (hash ^ (hash >> 11)).wrapping_mul(32769);
    Some(Self::new(provider, NonZeroU32::new(hash)?))
  }

  pub const fn keys(self) -> [u32; 2] {
    [self.provider.get(), self.field.get()]
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldUpdate {
  Value,
  List(UiListMode),
}

// The add and remove paths at 0x141A98644 and 0x141A98700 use an ID in the UI packet.
// The consumer at 0x141B1A297 goes directly to its subscribed-field dispatch.
#[repr(C)]
pub struct UiFieldById {
  vtable: u64,
  mode: u32,
  index: i32,
  count: u32,
  _padding: u32,
  field: FieldIdentity,
}

impl UiFieldById {
  pub fn new(base: usize, field: FieldIdentity, mode: UiListMode) -> Self {
    Self {
      vtable: base as u64 + u64::from(UI_BY_ID_VTABLE),
      mode: mode as u32,
      index: -1,
      count: 1,
      _padding: 0,
      field,
    }
  }
}

const _: () = {
  assert!(size_of::<FieldIdentity>() == 8);
  assert!(size_of::<UiFieldById>() == 32);
  assert!(offset_of!(UiFieldById, mode) == 8);
  assert!(offset_of!(UiFieldById, count) == 16);
  assert!(offset_of!(UiFieldById, field) == 24);
};

const CODE: &[(u32, &str)] = &[
  (
    SCRIPT_BY_ID,
    "56 57 55 53 48 83 EC 38 80 B9 10 2B 08 00 01 75 32 48 89 D6 48 89 CF E8 94 0B 66 04 48 8B 4F 08 8B 1E 48 39 C8 75 26 C5 F9 6E C3 C4 E3 79 22 46 04 01 48 8D 54 24 20 48 89 F9 C5 F9 7F 02 E8 6D 00 00 00 90 48 83 C4 38 5B 5D 5F 5E C3 8B 6E 04 48 8D B7 48 1A 00 00 48 89 F1 E8 B1 D9 4E 00 80 BF D0 63 00 00 01 75 2A BA 10 00 00 00 48 89 F1 E8 7B FE D5 00 48 85 C0 74 18 48 8B 00 48 85 C0 74 10 48 8D 0D 57 79 A2 05 89 58 08 89 68 0C 48 89 08 48 89 F1 48 83 C4 38 5B 5D 5F 5E E9 1E 3B 71 04",
  ),
  (0x022F_9BA0, "C7 01 80 0A AA D2 C3 CC"),
  (
    0x0576_5720,
    "48 85 D2 74 20 48 8D 05 E4 1A BB 00 48 89 02 8B 41 08 89 42 08 8B 41 0C 48 8D 0D 11 9D A4 00 89 42 0C 48 89 0A C3",
  ),
  (0x0230_ED70, "C7 01 F5 14 7C DE C3 CC"),
  (
    0x0225_BB90,
    "48 85 D2 74 2E 48 8D 05 74 8B 3C 04 48 89 02 48 8B 41 08 48 89 42 08 8B 41 10 89 42 10 48 8D 05 BC 9D 0B 04 48 89 02 8B 41 18 89 42 18 8B 41 1C 89 42 1C C3",
  ),
  (
    0x01A9_8700,
    "FF 50 10 48 8B 4C 24 20 48 B8 02 00 00 00 FF FF FF FF 4C 89 F2 48 89 44 24 30 C7 44 24 38 01 00 00 00 4C 89 7C 24 28 48 89 4C 24 40 4C 89 E9 49 8B 45 00 FF 50 08 4D 85",
  ),
  (
    0x01A9_8644,
    "FF 50 10 48 8B 44 24 20 48 B9 01 00 00 00 FF FF FF FF 4C 89 6C 24 28 48 89 DA 48 89 44 24 40 48 89 4C 24 30 C7 44 24 38 01 00 00 00 4C 89 F9 49 8B 07 FF 50 08 FF CD 83 FD 01",
  ),
  (
    0x0038_77D0,
    "56 57 48 83 EC 28 48 89 D7 48 89 CE 49 83 F8 02 72 27 42 8B 44 87 FC 4A 8D 14 85 FC FF FF FF 48 8D 4F 04 41 89 C0 E8 05 A1 A4 04 8B 0F 89 0E 89 46 04 48 83 C4 28 5F 5E C3 31 C0 B9",
  ),
  (
    0x04DD_1900,
    "48 83 EC 28 E8 17 00 00 00 8D 04 C0 89 C1 C1 E9 0B 31 C1 89 C8 C1 E0 0F 01 C8 48 83 C4 28 C3 CC 44 89 C0 48 85 D2 74 2B 45 31 C0 0F 1F 44 00 00 46 0F BE 0C 01 49 FF C0 41 01 C1 45 89 CA 41 C1 E2 0A 45 01 CA 44 89 D0 C1 E8 06 44 31 D0 4C 39 C2 75 DD",
  ),
  (
    0x01B1_A1FE,
    "0F 85 9A 01 00 00 C5 FB 10 47 08 48 8D 94 24 D0 00 00 00 48 89 F1 C5 F8 29 02 E8 03 D9 C6",
  ),
  (
    0x01B1_A297,
    "48 8B 47 18 48 8D 94 24 A0 00 00 00 48 89 F1 49 89 F8 48 89 02 E8 AF 0C 00 00",
  ),
];

pub fn identity_supported(image: &ImageView<'_>, base: u64) -> bool {
  ui_supported(image)
    && CODE.iter().all(|&(rva, body)| verified_rva(image, rva, body).is_some())
    && slots_match(
      image,
      base,
      SCRIPT_BY_ID_VTABLE,
      &[(0, 0x022F_9B20), (1, 0x022F_9B60), (3, 0x0576_5710), (8, 0x0576_5720)],
    )
    && slots_match(
      image,
      base,
      UI_BY_ID_VTABLE,
      &[
        (0, 0x0230_ED30),
        (1, 0x0230_ED80),
        (3, 0x014E_78F0),
        (8, 0x0225_BB90),
        (9, 0x0225_BBD0),
      ],
    )
}

fn slots_match(image: &ImageView<'_>, base: u64, vtable: u32, slots: &[(u32, u32)]) -> bool {
  slots
    .iter()
    .all(|&(slot, rva)| image.slice(vtable + 8 * slot, 8) == Some(&(base + u64::from(rva)).to_le_bytes()))
}
