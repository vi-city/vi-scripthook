use std::mem::offset_of;

use super::{DEFAULT_KEY, ObjectLayout};
use crate::{pe::ImageView, vm::verified_rva};

pub const UI_HANDLERS: [u32; 2] = [0x044C_C7C0, 0x044C_C720];
pub const UI_DISPATCH: u32 = 0x01B1_9F00;
const RECORD_VTABLE: u32 = 0x0662_46C0;

// GameModes type 1458 is allocated at PC 0x2C323A. Its constructor 0x05C39C
// registers this provider under 0xE136B659 and initializes the four list fields.
pub const TOOLTIP_LAYOUT: ObjectLayout = ObjectLayout {
  hash: 0x3B76_FA5E_8FF6_7248,
  name: 0x5993_81D5,
  bytes: 320,
  gc: 0x000C_7DCD_5EA1_F143,
};

// ScriptBase type 723 is the RSList<UiDynamicItem> allocated by that constructor.
pub const LIST_LAYOUT: ObjectLayout = ObjectLayout {
  hash: 0x55DF_1EBC_096F_A077,
  name: 0x847B_8FC4,
  bytes: 24,
  gc: 0x501B,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TooltipCard {
  Regular,
  Sticky,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum UiListMode {
  Added = 1,
  Removed = 2,
}

impl UiListMode {
  // GameModes methods 0x02248D / 0x006845 append, and 0x022592 / 0x006954 remove.
  // The engine record stores the offset after the object header.
  pub const fn payload_offset(self, card: TooltipCard) -> usize {
    match (self, card) {
      (Self::Added, TooltipCard::Regular) => 0x68,
      (Self::Removed, TooltipCard::Regular) => 0x70,
      (Self::Added, TooltipCard::Sticky) => 0x100,
      (Self::Removed, TooltipCard::Sticky) => 0x108,
    }
  }
}

// Workers 0x1444D1310 / 0x1444D1430 use the same 56-byte record.
// Its queue move routine at 0x145846B20 zeroes the source handle on transfer.
#[repr(C)]
pub struct UiNotification {
  vtable: u64,
  mode: u32,
  index: i32,
  count: u32,
  _padding: u32,
  pub handle: u32,
  _handle_padding: u32,
  payload_offset: u64,
  value: u32,
  key: u32,
  operation: u32,
  _tail: u32,
}

impl UiNotification {
  pub fn new(base: usize, handle: u32, mode: UiListMode, card: TooltipCard) -> Self {
    Self {
      vtable: (base + RECORD_VTABLE as usize) as u64,
      mode: mode as u32,
      index: -1,
      count: 1,
      _padding: 0,
      handle,
      _handle_padding: 0,
      payload_offset: mode.payload_offset(card) as u64,
      value: 0,
      key: DEFAULT_KEY,
      operation: 0,
      _tail: 0,
    }
  }
}

const _: () = {
  assert!(size_of::<UiNotification>() == 56);
  assert!(offset_of!(UiNotification, mode) == 8);
  assert!(offset_of!(UiNotification, index) == 12);
  assert!(offset_of!(UiNotification, count) == 16);
  assert!(offset_of!(UiNotification, handle) == 24);
  assert!(offset_of!(UiNotification, payload_offset) == 32);
  assert!(offset_of!(UiNotification, key) == 44);
  assert!(offset_of!(UiNotification, operation) == 48);
};

const CODE: &[(u32, &str)] = &[
  (
    UI_HANDLERS[0],
    "56 57 48 83 EC 28 83 79 10 00 48 89 CE 78 28 48 8D 3D 0A 7D 60 06 48 89 F9 E8 62 83 B3 FB 48 8B 06 48 8B 08 E8 27 4B 00",
  ),
  (
    UI_HANDLERS[1],
    "56 57 48 83 EC 28 83 79 10 00 48 89 CE 78 28 48 8D 3D AA 7D 60 06 48 89 F9 E8 02 84 B3 FB 48 8B 06 48 8B 08 E8 E7 4C 00",
  ),
  (
    0x044D_1310,
    "56 57 53 48 83 EC 60 48 8D 54 24 20 48 C7 02 00 00 00 00 E8 C8 81 75 FD 85 C0 75 08 48 83 C4 60 5B 5F 5E C3 48 8D 74 24 54 89 C7 48 89 F1 E8 0D 6C 04 FD 48 8B 44 24 20 48 B9 01 00 00 00 FF FF FF FF 48 8D 1D 67 33 15 02 48 89 4E DC C7 46 E4 01 00 00 00 48 89 5E D4 89 7E EC 48 89 46 F4 31 C0 89 46 FC 89 46 04 48 8D 74 24 28 48 89 F1 E8 1C 3E 44 01 48 89 F1 48 89 1E E8 61 F8 DB FC",
  ),
  (
    0x044D_1430,
    "56 57 53 48 83 EC 60 48 8D 54 24 20 48 C7 02 00 00 00 00 E8 A8 80 75 FD 85 C0 75 08 48 83 C4 60 5B 5F 5E C3 48 8D 74 24 54 89 C7 48 89 F1 E8 ED 6A 04 FD 48 8B 44 24 20 48 B9 02 00 00 00 FF FF FF FF 48 8D 1D 47 32 15 02 48 89 4E DC C7 46 E4 01 00 00 00 48 89 5E D4 89 7E EC 48 89 46 F4 31 C0 89 46 FC 89 46 04 48 8D 74 24 28 48 89 F1 E8 FC 3C 44 01 48 89 F1 48 89 1E E8 41 F7 DB FC",
  ),
  (
    UI_DISPATCH,
    "56 57 53 48 83 EC 60 80 B9 10 2B 08 00 01 0F 85 AF 00 00 00 48 89 D6 48 89 CF E8 01 E7 2C 03 48 8B 4F 08 48 39 C8 75 12 48 89 F9 48 89 F2 48 83 C4 60 5B 5F 5E E9 B6 00 00 00 48 8D 5C 24 30 C6 44 24 2F 01 48 89 D9 E8 94 00 00 00 48 8B 06 48 89 F1 48",
  ),
  (
    0x01B1_9FF0,
    "41 57 41 56 56 57 53 48 81 EC 00 01 00 00 C5 F8 29 BC 24 F0 00 00 00 C5 F8 29 B4 24 E0 00 00 00 48 8B 02 48 8D 5C 24 7C 48 89 CE 48 89 D7 48 89 D1 48 89 DA FF 50 08 8B 03",
  ),
  (
    0x0584_6AC0,
    "56 57 48 83 EC 28 48 89 D7 48 89 CE E8 AF E9 42 FB 80 BE 88 0E 00 00 01 75 25 48 8B 07 48 89 F9 FF 50 18 48 89 F1 48 89 C2 E8 02 02 00 00 48 85 C0 74 0C 48",
  ),
  (0x0584_6B10, "B8 38 00 00 00 C3"),
  (
    0x0584_6B20,
    "48 85 D2 74 49 48 8D 05 E4 DB DD 00 48 89 02 48 8B 41 08 48 89 42 08 8B 41 10 89 42 10 48 8D 05 7C DB DD 00 48 89 02 8B 41 18 C7 41 18 00 00 00 00 89 42 18 48 8B 41 20 48 89 42 20 8B 41 28 89 42 28 8B 41 2C 89 42 2C 8B 41 30 89 42 30",
  ),
];

pub fn ui_supported(image: &ImageView<'_>) -> bool {
  CODE.iter().all(|&(rva, body)| verified_rva(image, rva, body).is_some())
}
