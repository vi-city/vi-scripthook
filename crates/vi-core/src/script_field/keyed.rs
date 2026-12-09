use super::ObjectLayout;
use crate::{pe::ImageView, vm::verified_rva};

pub const KEYED_HANDLER: u32 = 0x044C_C950;
pub const KEYED_FIND: u32 = 0x056B_6C80;

// Shared type 11888, UiSocialMediaLivestreamScriptedApp. ClubVideo PC 0x023304 allocates it,
// Shared 0x24A5A2 registers it at key 0x87BA8D29, and ClubVideo 0x02838E notifies its fields.
pub const LIVESTREAM_LAYOUT: ObjectLayout = ObjectLayout {
  hash: 0x68BF_30BB_26A9_F710,
  name: 0xF87C_4D42,
  bytes: 40,
  gc: 0xE02B,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LivestreamField {
  FirstFlag,
  SecondFlag,
  State,
}

impl LivestreamField {
  pub const fn payload_span(self) -> (usize, usize) {
    match self {
      Self::FirstFlag => (0x20, 1),
      Self::SecondFlag => (0x21, 1),
      Self::State => (0x24, 4),
    }
  }
}

const CODE: &[(u32, &str)] = &[
  (
    KEYED_HANDLER,
    "56 57 48 83 EC 28 83 79 10 00 48 89 CE 78 2B 48 8D 3D 7A 7B 60 06 48 89 F9 E8 D2 81 B3 FB 48 8B 06 48 8B 50 08 8B 08 E8 84 48",
  ),
  (
    0x044D_1200,
    "56 57 48 83 EC 28 48 89 D6 89 CF E8 30 68 2B FC 48 8D 54 24 24 48 89 C1 49 89 F0 41 B9 02 00 00 00 89 3A",
  ),
  (
    0x056B_6C20,
    "56 57 48 83 EC 48 4C 89 C0 4C 8D 44 24 2C 48 8D 7C 24 30 44 89 4C 24 20 48 89 CE 41 89 10 48 89 FA 49 89 C1 E8 37 00 00 00 8B 07 85 C0 74 26 8B 4C 24 34 85 C9 74 1E 48 8D 54 24 38 4C 8D 44 24 40 89 02 89 4A 04 48 89 F1 49 C7 00 00 00 00 00 E8 DB 0E 0D FB 90 48 83 C4 48 5F 5E",
  ),
  (
    KEYED_FIND,
    "41 57 41 56 56 57 53 48 83 EC 20 8B 5C 24 70 48 C7 02 00 00 00 00 80 B9 10 2B 08 00 01 0F 85 8F 00 00 00 4C 89 CE 4D 89 C6 48 89 D7 49 89 CF E8 6C 19 73 FF 49 8B 4F 08 48 39 C8 75 75 41 8B 4F 18 4D 8B 7F 20 45 8B 06 4C",
  ),
  (
    0x0230_CA00,
    "48 85 D2 74 35 8B 41 08 C7 41 08 00 00 00 00 4C 8D 05 1A 2C EA 03 89 42 08 48 8D 05 80 2A EA 03 48 89 02 8B 41 10 89 42 10 8B 41 14 89 42 14 4C 89 02 48 8B 41 18 48 89 42 18 C3 CC CC CC",
  ),
];

pub fn keyed_supported(image: &ImageView<'_>) -> bool {
  CODE.iter().all(|&(rva, body)| verified_rva(image, rva, body).is_some())
}
