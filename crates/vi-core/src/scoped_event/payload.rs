//! Event payloads whose serializers and VM value descriptors agree.

#[path = "network_event_layouts.rs"]
mod network_event_layouts;
#[path = "payload_layouts.rs"]
mod payload_layouts;
#[path = "queued_layouts.rs"]
mod queued_layouts;
#[path = "writers.rs"]
mod writers;

use crate::{pe::ImageView, vm::verified_rva};

pub const MAX_BYTES: usize = 432;
const QUEUED_EVENT_VTABLE: u32 = 0x0620_DFE0;
const QUEUED_EVENT_WRITER: u32 = 0x026E_6B70;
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

pub fn indexed_layout(id: u32, event_hash: u32) -> Option<Layout> {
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

/// Matches the class set by the constructor and the hash stored by the event or mapped from its index.
pub fn direct_layout(event_hash: u32, vtable: u32, writer: u32) -> Option<Layout> {
  let index = payload_layouts::DIRECT
    .binary_search_by_key(&vtable, |&(table, ..)| table)
    .ok()?;
  let (_, hash, target, bytes) = payload_layouts::DIRECT[index];
  (event_hash == hash && writer == target).then_some(Layout { bytes, reference: None })
}

pub fn clear_unused_payload_bytes(vtable: u32, bytes: &mut [u8]) -> Option<()> {
  match vtable {
    // 0x1454256D2 initializes one byte at +40 before the two DWORDs at +44 and +48.
    0x0618_7370 => bytes.get_mut(1..4)?.fill(0),
    // 0x141D107D6 through 0x141D107E1 initialize fourteen bytes. The clone copies all sixteen.
    0x0618_73E0 | 0x0618_7450 => bytes.get_mut(14..16)?.fill(0),
    // 0x1422063DB through 0x1422063FE initialize ten of the twelve copied bytes.
    0x0618_7750 | 0x0618_77C0 => bytes.get_mut(10..12)?.fill(0),
    // 0x1426E74EA, 0x1417CAEBD and 0x141903506 initialize a DWORD and one byte.
    0x0620_E220 | 0x0624_6D70 => bytes.get_mut(5..8)?.fill(0),
    // 0x1426F44C0 writes a byte and DWORD at offsets 32 and 36, then copies the gap.
    0x0622_5D30 | 0x062B_7BD0 => bytes.get_mut(33..36)?.fill(0),
    // 0x1426FB730 initializes the byte at 44. The writer includes its trailing alignment.
    0x0623_1790 | 0x062C_2000 => bytes.get_mut(45..48)?.fill(0),
    // 0x1438E1414 initializes the fields around these gaps. Both ID-276 writers copy the entire record.
    0x0651_D600 | 0x0651_DA70 => {
      bytes.get_mut(60..64)?.fill(0);
      bytes.get_mut(92..96)?.fill(0);
      bytes.get_mut(120..128)?.fill(0);
    }
    // 0x145D229A0 initializes byte 12 to NUL. 0x14323AE80 copies up to 127 characters plus NUL.
    0x063A_6980 | 0x063A_69F0 | 0x063D_C2D0 => clear_text_tail(bytes.get_mut(12..140)?)?,
    // The copies at 0x14323C0B8/0x14323C132 and 0x14323C15F terminate each field separately.
    0x063D_C260 => {
      clear_text_tail(bytes.get_mut(4..132)?)?;
      clear_text_tail(bytes.get_mut(144..272)?)?;
    }
    _ => {}
  }
  Some(())
}

fn clear_text_tail(text: &mut [u8]) -> Option<()> {
  let end = text.iter().position(|&byte| byte == 0)?;
  text[end..].fill(0);
  Some(())
}

/// Category 4 queues an untraced record by the script type's hash.
pub fn queued_layout(event_hash: u32, vtable: u32, writer: u32) -> Option<Layout> {
  if vtable != QUEUED_EVENT_VTABLE || writer != QUEUED_EVENT_WRITER {
    return None;
  }
  Some(Layout {
    bytes: queued_payload_bytes(event_hash)
      .or_else(|| network_event_bytes(event_hash))
      .or_else(|| layout_bytes(queued_layouts::SUBSCRIBED_LAYOUTS, event_hash))?,
    reference: None,
  })
}

pub fn queued_payload_bytes(event_hash: u32) -> Option<u16> {
  layout_bytes(queued_layouts::LAYOUTS, event_hash)
}

pub fn network_event_bytes(event_hash: u32) -> Option<u16> {
  layout_bytes(network_event_layouts::LAYOUTS, event_hash)
}

fn layout_bytes(layouts: &[(u32, u16)], event_hash: u32) -> Option<u16> {
  let at = layouts.binary_search_by_key(&event_hash, |&(hash, _)| hash).ok()?;
  Some(layouts[at].1)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Span {
  Exact(u16),
  AtMost(u16),
  NoWrite(i32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Writer {
  pub rva: u32,
  pub span: Span,
  pub reference: Option<ReferenceKind>,
}

impl Writer {
  pub fn matches(self, layout: Layout) -> bool {
    let fits = match self.span {
      Span::Exact(bytes) => bytes == layout.bytes,
      Span::AtMost(bytes) => (1..=bytes).contains(&layout.bytes),
      Span::NoWrite(status) => status == 0 && (1..=MAX_BYTES).contains(&usize::from(layout.bytes)),
    };
    fits
      && self.reference == layout.reference.map(|reference| reference.kind)
      && layout.reference.is_none_or(|reference| reference.writer == self.rva)
  }
}

/// The bytes come from the executable or its mapped image. No writer is used until its body is verified.
pub fn verified_writers(image: &ImageView<'_>) -> Vec<Writer> {
  let mut writers: Vec<_> = writers::WRITERS
    .iter()
    .filter_map(|&(rva, code_bytes, bytes, digest, reference)| {
      let code = image.slice(rva, usize::from(code_bytes))?;
      (fingerprint(code) == digest).then_some(Writer {
        rva,
        span: Span::Exact(bytes),
        reference,
      })
    })
    .chain(queued_writer(image))
    .chain(status_writers(image))
    .collect();
  writers.sort_unstable_by_key(|writer| writer.rva);
  writers
}

fn status_writers<'a>(image: &'a ImageView<'_>) -> impl Iterator<Item = Writer> + 'a {
  [(0x0000_4810, "31 C0 C3", 0), (0x0055_2F00, "B8 03 00 00 00 C3", 3)]
    .into_iter()
    .filter_map(|(rva, body, status)| {
      Some(Writer {
        rva: verified_rva(image, rva, body)?,
        span: Span::NoWrite(status),
        reference: None,
      })
    })
}

fn queued_writer(image: &ImageView<'_>) -> Option<Writer> {
  // 0x14447B559 reads descriptor size and 32-bit hash before enqueueing.
  verified_rva(
    image,
    0x0447_B53B,
    "48 8B 47 10 48 89 F2 89 C1 48 83 E0 F8 83 E1 03 83 F9 01 48 8D 0D FB 91 74 06 48 0F 45 C8 44 0F B7 41 70 8B 49 18",
  )?;
  // 0x141F9FBE0 preserves the hash and copies no more than 432 bytes into the event's inline storage.
  verified_rva(
    image,
    0x01F9_FC25,
    "C7 46 10 76 F8 BA E1 48 89 06 C7 86 DC 01 00 00 FF 00 00 00 89 AE D8 01 00 00 E8 3C 09 FA 03 41 B8 B0 01 00 00 81 FB B0 01 00 00 4C 89 F1 48 89 FA 44 0F 42 C3",
  )?;
  let rva = verified_rva(
    image,
    QUEUED_EVENT_WRITER,
    "48 83 EC 28 48 89 D0 48 85 D2 74 22 41 81 F8 B0 01 00 00 77 20 48 89 CA 45 89 C0 48 89 C1 48 83 C2 28 E8 C9 99 85 03 31 C0 48 83 C4 28 C3",
  )?;
  Some(Writer {
    rva,
    span: Span::AtMost(MAX_BYTES as u16),
    reference: None,
  })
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

pub fn typed_enqueue_rvas(image: &ImageView<'_>) -> Option<(u32, u32)> {
  let binder = verified_rva(
    image,
    0x0446_5250,
    "56 48 83 EC 30 83 79 10 00 48 89 CE 0F 88 92 00 00 00 48 8D 0D 77 F2 66 06 E8 D2 F8 B9 FB",
  )?;
  verified_rva(image, 0x0446_52DC, "E8 3F 62 01 00 48 8D 0D F8 F1 66 06")?;
  Some((binder, verified_enqueue_worker(image)?))
}

pub fn network_event_rvas(image: &ImageView<'_>) -> Option<(u32, u32)> {
  let binder = verified_rva(
    image,
    0x0446_5310,
    "56 48 83 EC 30 83 79 10 00 48 89 CE 0F 88 92 00 00 00 48 8D 0D B7 F1 66 06 E8 12 F8 B9 FB 48 8B 0E",
  )?;
  verified_rva(
    image,
    0x0446_5395,
    "48 8B 09 48 8B 50 10 E8 4F 5D E6 FC 48 8D 0D 38 F1 66 06 E8 03 87 93 00 90 48 83 C4 30 5E C3",
  )?;
  verified_rva(
    image,
    0x012C_B0F0,
    "48 89 C8 89 D1 48 83 E2 F8 83 E1 03 83 F9 01 48 8D 0D 4A 96 8F 09 48 0F 45 CA 44 0F B7 41 70 48 89 C2 8B 49 18 E9 06 00 00 00 CC CC CC CC CC CC",
  )?;
  verified_rva(
    image,
    0x01F9_FC39,
    "89 AE D8 01 00 00 E8 3C 09 FA 03 41 B8 B0 01 00 00 81 FB B0 01 00 00 4C 89 F1 48 89 FA 44 0F 42 C3 E8 01 09 FA 03 48 89 F0 48",
  )?;
  Some((binder, verified_enqueue_worker(image)?))
}

fn verified_enqueue_worker(image: &ImageView<'_>) -> Option<u32> {
  queued_writer(image)?;
  verified_rva(
    image,
    0x012C_B120,
    "56 48 81 EC 00 02 00 00 48 89 D0 89 CA 45 0F B7 C8 48 8D 4C 24 20 49 89 C0 E8 A2 4A CD 00 48 8B 0D 4B C7 B2 08 48 85 C9 74 2D",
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
