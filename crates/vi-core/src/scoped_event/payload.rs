//! Layouts for category-0 events whose serializers and VM value descriptors agree.

#[path = "payload_layouts.rs"]
mod payload_layouts;
#[path = "writers.rs"]
mod writers;

use crate::{pe::ImageView, vm::verified_rva};

pub const MAX_BYTES: usize = 216;
pub const WRITER_SLOT: usize = 0x38;
pub const TEXT_QUEUE: u32 = 0x09E2_4DC8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReferenceKind {
  Text,
  Array32,
  Array64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reference {
  pub offset: usize,
  pub kind: ReferenceKind,
  pub writer: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
  pub bytes: u16,
  pub reference: Option<Reference>,
}

const MANAGED: &[(u32, u32, u16, Reference)] = &[
  (443, 0xB0F3DEC3, 96, reference(56, ReferenceKind::Array32, 0x0270_7620)),
  (600, 0x3CEEC525, 96, reference(48, ReferenceKind::Array32, 0x0270_7A80)),
  (618, 0x9844A6ED, 16, reference(0, ReferenceKind::Text, 0x0270_BE00)),
  (619, 0x87C3D2B8, 8, reference(0, ReferenceKind::Text, 0x0270_BEB0)),
  (620, 0xC6791F88, 16, reference(0, ReferenceKind::Text, 0x0270_BE00)),
  (637, 0x00FFFB9C, 24, reference(16, ReferenceKind::Array64, 0x0270_7540)),
];

const fn reference(offset: usize, kind: ReferenceKind, writer: u32) -> Reference {
  Reference { offset, kind, writer }
}

pub fn layout(category: u32, id: u32, event_hash: u32) -> Option<Layout> {
  if category != 0 {
    return None;
  }
  if let Some(&(_, _, bytes, reference)) = MANAGED.iter().find(|&&(key, hash, ..)| key == id && hash == event_hash) {
    return Some(Layout {
      bytes,
      reference: Some(reference),
    });
  }
  let slot = payload_layouts::PLAIN
    .binary_search_by_key(&id, |&(key, ..)| key)
    .ok()?;
  let (_, expected_hash, bytes) = payload_layouts::PLAIN[slot];
  (event_hash == expected_hash).then_some(Layout { bytes, reference: None })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Writer {
  pub rva: u32,
  pub bytes: u16,
  pub reference: Option<ReferenceKind>,
}

impl Writer {
  pub fn matches(self, layout: Layout) -> bool {
    self.bytes == layout.bytes
      && self.reference == layout.reference.map(|reference| reference.kind)
      && layout.reference.is_none_or(|reference| reference.writer == self.rva)
  }
}

/// The bytes come from the executable or its mapped image. No writer is used until its body is verified.
pub fn verified_writers(image: &ImageView<'_>) -> Vec<Writer> {
  writers::WRITERS
    .iter()
    .filter_map(|&(rva, code_bytes, bytes, digest, reference)| {
      let code = image.slice(rva, usize::from(code_bytes))?;
      (fingerprint(code) == digest).then_some(Writer { rva, bytes, reference })
    })
    .collect()
}

fn fingerprint(code: &[u8]) -> u64 {
  code.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
    (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01B3)
  })
}

const SUPPORT_CODE: &[(u32, &str)] = &[
  (0x009D_4320, "48 89 C1 48 89 FA 41 FF 51 38 89 C7 EB 05 BF 05 00 00"),
  (
    0x01FE_B921,
    "E8 CA 18 1D FE 4C 8D B3 B0 00 00 00 4C 89 F1 E8 0B 92 01 FE FF 8B A8 00 00 00 48 89 F9 8B 83 A4 00 00 00 FF C0 83 F8 08 41 0F 44 C7 89 83 A4 00 00 00 48 98 48 C1 E0 04 48 8D 54 03 20",
  ),
  (0x0047_EB0D, "44 0F B6 42 0F 45 84 C0 78 06 0F B7 4A 08 EB 06 44 89 C1"),
  (
    0x051A_4427,
    "89 6E 08 89 5E 0C 44 89 76 10 48 89 7E 20 8A 47 6C 8A 56 14 A8 1C",
  ),
];

pub fn dispatch_rva(image: &ImageView<'_>) -> Option<u32> {
  for &(rva, body) in SUPPORT_CODE {
    verified_rva(image, rva, body)?;
  }
  verified_rva(
    image,
    0x029C_C370,
    "56 57 48 83 EC 28 83 79 10 00 48 89 CE 78 3B 48 8D 3D 5A 81 10 08 48 89 F9 E8 B2 87 63 FD 48 8B 06 44 8B 48 18 4C 8B 40 10 8B 08",
  )
}

pub fn array_span(header: &[u8; 40], width: usize, element_type: usize) -> Option<usize> {
  // 0x1451A4400 initializes count, capacity, stride and the element descriptor before the data.
  let count = u32::from_le_bytes(header[8..12].try_into().ok()?);
  let capacity = u32::from_le_bytes(header[12..16].try_into().ok()?);
  let stride = u32::from_le_bytes(header[16..20].try_into().ok()?) as usize;
  let actual_type = usize::from_le_bytes(header[32..40].try_into().ok()?);
  if count > capacity || stride != width || actual_type != element_type {
    return None;
  }
  (count as usize).checked_mul(width)
}
