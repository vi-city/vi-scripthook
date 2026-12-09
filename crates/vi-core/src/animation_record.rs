//! Engine records produced by CREATE_MANAGED_ANIMATION_RECORD_FROM_ENTRIES in build 1.0.2.1.

use crate::{pe::ImageView, vm::verified_rva};

/// Two hashes and the value kind passed by the AnimScript composer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
  pub target_hash: u32,
  pub parameter_hash: u32,
  pub kind: u8,
}

pub const ENTRY_BYTES: usize = 12;
pub const MAX_DWORDS: usize = u16::MAX as usize + 1;

#[repr(C, align(4))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PackedEntry(pub [u8; ENTRY_BYTES]);

pub const DESCRIPTOR: u32 = 0x098F_A550;
pub const DESCRIPTOR_HASH: u64 = 0xFD48_4C2D_B8F1_6C00;
pub const DESCRIPTOR_NAME: u32 = 0x07EC_44AA;
pub const PAYLOAD_BYTES: u16 = 32;
pub const PAYLOAD_VTABLE: u32 = 0x0655_E328;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryError {
  Kind(u8),
  OffsetOverflow,
  Allocation,
}

/// Build the span consumed by 0x145121FA0 and 0x144DB8F30. The two hashes are ordered as in
/// the native's rotated temporary. Byte 9 uses the 0x1F flags in the original script and the
/// native record builder at 0x1407D37F0.
pub fn pack(entries: &[Entry]) -> Result<Vec<PackedEntry>, EntryError> {
  let mut counts = [0u16; 5];
  for entry in entries {
    let count = counts
      .get_mut(usize::from(entry.kind))
      .ok_or(EntryError::Kind(entry.kind))?;
    *count = count.checked_add(1).ok_or(EntryError::OffsetOverflow)?;
  }
  // 0x144DB9750 starts the kind groups at aligned dword offsets. 0x144DB96E0 stores each offset as a u16.
  let dwords: usize = counts
    .into_iter()
    .zip([(4, 16), (4, 16), (4, 16), (2, 8), (1, 4)])
    .map(|(count, (width, alignment))| (usize::from(count) * width).next_multiple_of(alignment))
    .sum();
  if dwords > MAX_DWORDS {
    return Err(EntryError::OffsetOverflow);
  }
  let mut packed = Vec::new();
  packed
    .try_reserve_exact(entries.len())
    .map_err(|_| EntryError::Allocation)?;
  for entry in entries {
    let mut record = [0; ENTRY_BYTES];
    record[..4].copy_from_slice(&entry.parameter_hash.to_le_bytes());
    record[4..8].copy_from_slice(&entry.target_hash.to_le_bytes());
    record[8] = entry.kind;
    record[9] = 0x1F;
    packed.push(PackedEntry(record));
  }
  Ok(packed)
}

pub struct RecordRvas {
  pub handler: u32,
  pub allocate: u32,
  pub free: u32,
  pub init_outer: u32,
  pub init_inner: u32,
  pub init_view: u32,
  pub build_inner: u32,
  pub link: u32,
  pub destroy_outer: u32,
  pub destroy_inner: u32,
  pub allocate_vm: u32,
  pub attach_vm: u32,
  pub pin_vm: u32,
  pub unpin_vm: u32,
}

// Order follows RecordRvas so each callable address comes from a checked body.
const ROUTINES: &[(u32, &str); 14] = &[
  (
    0x03ED_6F10,
    "56 48 83 EC 20 83 79 10 00 48 89 CE 78 1B 48 8B 06 48 8B 08 8B 50 08 E8 A4 31 E9 FC",
  ),
  (0x04F9_7130, "BA 10 00 00 00 E9 36 50 E0 FF"),
  (0x04D9_C130, "E9 1B 00 00 00"),
  (
    0x04E3_F570,
    "48 89 C8 C5 F8 57 C0 C5 FC 11 41 10 C5 FC 11 01 C7 41 30 01 00 00 00",
  ),
  (
    0x04F9_2480,
    "C5 F8 57 C0 48 89 C8 48 BA 00 00 00 00 20 00 00 00 C5 FC 11 01 C7 41 20 01 00 00 00",
  ),
  (
    0x0512_1FA0,
    "56 57 53 48 83 EC 20 44 89 C8 4C 89 C6 89 D7 4C 8D 0D 12 CC A9 05 45 31 C0 48 89 CB 89 C2 E8 1D 00 00 00",
  ),
  (
    0x04DB_8F30,
    "56 57 48 83 EC 28 48 89 51 08 48 89 D7 48 89 CE 48 8B 01 48 8D 0D 26 4A 41",
  ),
  (
    0x0521_D420,
    "56 57 55 53 48 83 EC 28 0F B6 6C 24 70 44 89 CB 4C 89 C7 48 89 CE E8 75 1F C2 FF",
  ),
  (0x04E3_F350, "E9 0B 00 00 00"),
  (0x0521_D280, "E9 1B 00 00 00"),
  (
    0x002A_5CA0,
    "56 48 83 EC 20 48 89 D0 48 8B 92 98 00 00 00 48 89 CE 48 89 C1 E8 86 35 0C 05",
  ),
  (
    0x00D6_A2A0,
    "56 48 83 EC 20 48 89 CE E8 23 00 00 00 48 8D 05 74 40 7F 05 48 8D 0D 75 40 7F 05 48 89 06 48 89 4E 18",
  ),
  (
    0x0517_1EC0,
    "65 48 8B 04 25 58 00 00 00 48 89 CA 48 8D 0D AD 1C A5 05 48 8B 00 48 63 80 58 14 00",
  ),
  (
    0x0517_1EF0,
    "65 48 8B 04 25 58 00 00 00 89 CA 48 8D 0D 7E 1C A5 05 48 8B 00 48 63 80 58 14 00 00",
  ),
];

const LAYOUT_CODE: &[(u32, &str)] = &[
  (
    0x04DB_9716,
    "41 C1 E0 02 46 8B 4C 04 20 66 44 89 4C 0F 0A 48 83 C1 0C 45 03 0C 10 46 89 4C 04 20",
  ),
  (
    0x00D6_A17A,
    "C4 63 FB F0 0C 13 20 4C 89 48 F8 44 8A 4C 13 08 48 83 C2 10 44 88 08 48 83 C0 0C 48 39 D1 75 E0",
  ),
  (
    0x00D6_A19E,
    "48 8D 5D B0 89 FA 45 31 C9 48 89 D9 E8 F1 7D 3B 04 48 83 C4 20 48 8B 7D F8 48 83 EC 20 48 89 D9",
  ),
  (0x00D6_A1CD, "48 89 FA 45 31 C0 45 31 C9 C6 44 24 20 01 E8 40 32 4B 04"),
  (
    0x03EE_4370,
    "48 83 EC 58 8B 05 DA C3 A4 05 4C 8D 4C 24 50 48 BA 00 6C F1 B8 2D 4C 48 FD 41 B8 AA 44 EC 07 C7 44 24 30 08 00 00 00 C7 44 24 28 20 00 00 00",
  ),
];

pub fn routines(image: &ImageView<'_>) -> Option<RecordRvas> {
  for &(rva, body) in LAYOUT_CODE.iter().chain(ROUTINES.iter()) {
    verified_rva(image, rva, body)?;
  }
  let [
    handler,
    allocate,
    free,
    init_outer,
    init_inner,
    init_view,
    build_inner,
    link,
    destroy_outer,
    destroy_inner,
    allocate_vm,
    attach_vm,
    pin_vm,
    unpin_vm,
  ] = ROUTINES.map(|(rva, _)| rva);
  Some(RecordRvas {
    handler,
    allocate,
    free,
    init_outer,
    init_inner,
    init_view,
    build_inner,
    link,
    destroy_outer,
    destroy_inner,
    allocate_vm,
    attach_vm,
    pin_vm,
    unpin_vm,
  })
}
