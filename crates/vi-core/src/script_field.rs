//! The provider and subscriber registries and field notifications in build 1.0.2.1.

use std::mem::offset_of;

use crate::{pe::ImageView, vm::verified_rva};

mod identity;
mod keyed;
mod registry;
mod ui_lists;

pub use identity::{FieldIdentity, FieldUpdate, SCRIPT_BY_ID, UiFieldById, identity_supported};
pub use keyed::{KEYED_FIND, KEYED_HANDLER, LIVESTREAM_LAYOUT, LivestreamField, keyed_supported};
pub use registry::{BUCKET_BYTES, Registry, RegistryError, SharedProvider, provider_hash};
pub use ui_lists::{
  LIST_LAYOUT, TOOLTIP_LAYOUT, TooltipCard, UI_DISPATCH, UI_HANDLERS, UiListMode, UiNotification, ui_supported,
};

pub const PROVIDER_BINDER: u32 = 0x044C_CEE0;
pub const HANDLER: u32 = 0x044C_C9A0;
pub const MANAGER: u32 = 0x0078_7A40;
pub const THREAD: u32 = 0x04DE_8620;
pub const SCRIPT_QUEUE: u32 = 0x01F6_B750;
pub const FIND_REGISTERED_FIELD: u32 = 0x0230_22B0;
pub const PUBLISH_FIELD: u32 = 0x0078_7B50;
pub const PROVIDERS: u32 = 0x09E2_4948;
pub const PROVIDER_VTABLE: u32 = 0x061A_B800;
pub const PROVIDER_CONTROL_VTABLE: u32 = 0x0662_5660;
pub const SUBSCRIBERS_OFFSET: usize = 24;
pub const PROVIDER_KEY_OFFSET: usize = 1192;
pub const PROVIDER_HANDLE_OFFSET: usize = 1216;
pub const MANAGER_THREAD_OFFSET: usize = 8;
pub const MANAGER_ACTIVE_OFFSET: usize = 535_312;
pub const SCRIPT_QUEUE_OFFSET: usize = 6728;
const SCRIPT_RECORD_VTABLE: u32 = 0x061A_F590;
const KEYED_RECORD_VTABLE: u32 = 0x061A_F630;
pub const DEFAULT_KEY: u32 = 0x3E97_B7D7;
pub const SCRIPT_MODE: u32 = 2;

// ScriptBase type 717 (0xE435BF6C). BillionaireFun registers this type and writes its first
// two payload bytes as bools immediately before submitting them.
pub const ACTIVITY_LAYOUT: ObjectLayout = ObjectLayout {
  hash: 0x550D_670E_AFD8_9A6F,
  name: 0x75C7_C5F1,
  bytes: 12,
  gc: 0x61,
};

pub struct ObjectLayout {
  pub hash: u64,
  pub name: u32,
  pub bytes: u16,
  pub gc: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ActivityField {
  FirstFlag = 0,
  SecondFlag = 1,
}

impl ActivityField {
  pub const fn payload_offset(self) -> usize {
    self as u8 as usize
  }
}

/// 0x141517F60 enqueues this record. The queue's move method at 0x1414E7900 transfers the
/// handle by writing zero to the source, so the original owner knows whether to release it.
#[repr(C)]
pub struct ScriptNotification {
  vtable: usize,
  pub handle: u32,
  _padding: u32,
  key: u32,
  mode: u32,
  payload_offset: u64,
}

impl ScriptNotification {
  pub fn new(base: usize, handle: u32, key: Option<u32>, payload_offset: usize) -> Self {
    Self {
      vtable: base + key.map_or(SCRIPT_RECORD_VTABLE, |_| KEYED_RECORD_VTABLE) as usize,
      handle,
      _padding: 0,
      key: key.unwrap_or(DEFAULT_KEY),
      mode: SCRIPT_MODE,
      payload_offset: payload_offset as u64,
    }
  }
}

#[cfg(target_pointer_width = "64")]
const _: () = {
  assert!(size_of::<ScriptNotification>() == 32);
  assert!(offset_of!(ScriptNotification, handle) == 8);
  assert!(offset_of!(ScriptNotification, key) == 16);
  assert!(offset_of!(ScriptNotification, payload_offset) == 24);
};

const CODE: &[(u32, &str)] = &[
  (
    HANDLER,
    "56 57 48 83 EC 28 83 79 10 00 48 89 CE 78 28 48 8D 3D 2A 7B 60 06 48 89 F9 E8 82 81 B3 FB 48 8B 06 48 8B 08 E8 47 B5 04 FD",
  ),
  (
    PROVIDER_BINDER,
    "56 48 83 EC 30 83 79 10 00 48 89 CE 0F 88 89 00 00 00 48 8D 0D E7 75 60 06 E8 42 7C B3 FB 48 8B 06 48 8B 15 70",
  ),
  (
    0x059D_44B0,
    "56 57 48 83 EC 28 8B 02 48 89 CF 48 89 D6 4C 8D 44 24 24 48 8D 0D 7E 04 45 04 48 89 FA 41 89 00 E8 BB 00 00 00 80 7F 10 01 75 29 8B 47 0C 8B 16 C5 F8 57 C0 89 C1 83 E0 0F C1 E9 04 48 8D 04 40",
  ),
  (
    0x059D_4590,
    "41 57 41 56 56 57 55 53 48 83 EC 28 44 8B 11 45 85 D2 0F 84 16 01 00 00 41 8B 30 41 8D 7A FF 89 F0 C1 E8 10 31 F0 69 C0 6B CA EB 85 41 89 C1 41 C1 E9 0D 41 31 C1 41 69 C1 35 AE B2 C2 41 89 C1 41 C1",
  ),
  (
    0x01CB_7F30,
    "41 56 56 57 53 48 83 EC 28 48 8D 05 78 02 4E 04 4C 8B 74 24 70 48 89 CE 44 89 CB 4C 89 C7 48 89 01 48 83 C1 08 8B 02 48 8D 54 24 24 89 02 E8 2D 7F 00 00 48 8D 05 8E 38 4F 04 48 8D 0D 8F 38 4F 04 48 8D 15 08 39 4F 04 45 31 C9 48 89 06 48 89 4E 08 48 8D 0D C7 39 4F 04 48 8D 05 D0 39 4F 04 48 89 56 20 48 8D 96 CC 04 00 00 48 89 8E B8 04 00 00 48 89 86 C0 04 00 00 48 C7 86 C8 04 00 00 00 00 00 00 89 9E D0 04 00 00 48 8D 8E C8 04 00 00 41 8B 06 89 86 D4 04 00 00 4C 8B",
  ),
  (
    0x059D_4340,
    "41 57 41 56 56 57 53 48 83 EC 70 89 4C 24 2C 85 C9 0F 84 21 01 00 00 49 89 D6 89 CE E8 3F 01 00 00 48 85 C0 0F 84 0E 01 00 00 49 8B 0E 4C 8B 00 48 8B 09 8B 79 18 48 89 C1 89 FA 41 FF 50 18 48 85 C0 0F 84 F0 00 00 00 48 8D 5C 24 58 48 8D 54 24 2C 48 89 D9 E8 16 01 00 00 80 7B 10 01 0F 85 D4 00 00 00 8B 44 24 64 89 C1 83 E0 0F C1 E9 04 48 8D 04 40 48 69 C9 90 01 00 00 48 03 4C 24 58 48 8D 5C C1 18 B9 D8 04 00 00 E8 61 2D 5C FF 49 89 C7 48 85 C0 74 65 C7 44 24 28 00 00 00 00 48 8B 0D 92 9D 1F",
  ),
  (
    0x01B1_8330,
    "41 57 41 56 41 55 41 54 56 57 55 53 48 83 EC 48 C5 F9 7F 74 24 30 48 8B 01 48 89 D6 48 89 CB FF 50 50 48 8B 46 08 48 85 C0 0F 84 63 01 00 00 83 78 08 00 0F 8E 46 01 00 00 F0 FF 40 08 48 8B 06 48 8B 7E 08 48 85 C0 0F 84 23 01 00 00 8B A8 A8 04 00 00 44 8B 73 18 48 8B 53 20 44 89 F1 41 89 E8 E8 3A 02 00 00 84 C0",
  ),
  (
    0x0230_23C0,
    "41 57 41 56 41 54 56 57 55 53 48 83 EC 20 8B 41 18 4C 8B 71 20 48 89 D6 48 89 CF 89 C5 C1 E5 04 0F 84 70 01 00 00 31 C9 45 31 E4 45 89 E0 44 89 E2",
  ),
  (MANAGER, "48 8B 05 61 D3 69 09 C3"),
  (
    THREAD,
    "56 48 83 EC 20 65 48 8B 04 25 58 00 00 00 48 8B 08 48 8B 81 10 04 00 00 48 83 F8 FF 74 06",
  ),
  (
    SCRIPT_QUEUE,
    "56 57 48 83 EC 28 48 89 D7 48 89 CE E8 1F 9D D0 FE 80 BE 88 49 00 00 01 75 25 48 8B 07 48 89 F9 FF 50 18 48 89 F1 48 89 C2 E8 E2 C1 57 FF 48 85 C0 74 0C 48 8B 10 48 8B 07 48 89 F9 FF 50 40 48 89 F1",
  ),
  (
    0x014E_7900,
    "48 85 D2 74 35 8B 41 08 C7 41 08 00 00 00 00 4C 8D 05 7A 7C CC 04 89 42 08 48 8D 05 20 7C CC 04 48 89 02 8B 41 10 89 42 10 8B 41 14 89 42 14 4C 89 02 48 8B 41 18 48 89 42 18 C3 CC",
  ),
  (
    0x01C2_94F0,
    "56 57 53 48 83 EC 40 48 8D 5C 24 2F 48 89 D6 48 89 CF 48 89 DA C6 03 00 E8 93 28 71 FF 48 89 C1 31 C0 80 3B 01 0F 85 D1 00 00 00 48 29 CF 48 83 C7 F8 48 89 3E 48 89 4C 24 30 48 8B 05",
  ),
  (
    0x0186_81E0,
    "41 57 41 56 41 55 41 54 56 57 53 49 89 CA 49 89 D1 48 B9 FF FF FF FF FF FF FF 00 45 84 C0",
  ),
  (0x0151_7F50, "C7 01 D7 B7 97 3E C3"),
  (
    FIND_REGISTERED_FIELD,
    "41 56 56 57 53 48 83 EC 58 48 C7 02 00 00 00 00 80 B9 10 2B 08 00 01 75 68 4C 89 CE 4C 89 C7 48 89 D3 49 89 CE E8 46 63 AE 02 49 8B 56 08 48 39 D0 75 4E 4C 8D 44 24 20 8B 84 24 A0 00 00 00 4C 89 F1 4C 8D 0D A7 00 00 00 49 89 18 49",
  ),
  (
    PUBLISH_FIELD,
    "55 41 56 56 57 53 48 81 EC A0 00 00 00 48 8D AC 24 80 00 00 00 44 8B 51 18 45 85 D2 0F 84 3F 02 00 00 44 8B 1A 4C 8B 49 20 41 FF CA 44 89 DE 44 89 D8 40 80 E6 7F C1 E8 07 C5 F9 6E C6 C4 E2 79 78 C0 44 21 D0 48 69",
  ),
];

pub fn supported(image: &ImageView<'_>) -> bool {
  CODE.iter().all(|&(rva, body)| verified_rva(image, rva, body).is_some())
}
