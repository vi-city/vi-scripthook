use vi_core::scoped_event::{Registry, batch};

#[test]
fn scoped_event_cursor_clamps_within_the_current_list() {
  assert_eq!(batch(0, 3, 9), 0..3);
  assert_eq!(batch(7, u32::MAX, 9), 7..9);
  assert_eq!(batch(9, 3, 9), 9..9);
  assert_eq!(batch(11, 3, 9), 11..11);
  assert_eq!(batch(7, 0, 9), 7..7);
}

#[test]
fn scoped_event_registry_checks_active_indices_and_physical_slots() {
  let registry = Registry::for_category(4).expect("verified category");
  assert_eq!(registry.event_id, 472);
  assert_eq!(registry.count_offset(), 1292);
  assert_eq!(registry.index_offset(63, 64), Some(1290));
  assert_eq!(registry.index_offset(63, 63), None);
  assert_eq!(registry.index_offset(1, 65), None);
  assert_eq!(registry.object_offset(63), Some(1024));
  assert_eq!(registry.object_offset(64), None);
  assert!(Registry::for_category(9).is_none());
  assert!(Registry::for_category(u32::MAX).is_none());
}

#[test]
fn scoped_event_payload_requires_both_the_vm_type_and_the_live_serializers_size() {
  use vi_core::scoped_event::payload::{ReferenceKind, Writer, layout};

  let layout = layout(0, 637, 0x00FF_FB9C).expect("heat trace payload");
  let reference = layout.reference.expect("array field");
  assert_eq!(layout.bytes, 24);
  assert_eq!(reference.offset, 16);
  assert_eq!(reference.kind, ReferenceKind::Array64);
  let writer = Writer {
    rva: 0x0270_7540,
    bytes: 24,
    reference: Some(ReferenceKind::Array64),
  };
  assert!(writer.matches(layout));
  assert!(!Writer { bytes: 32, ..writer }.matches(layout));
  assert!(
    !Writer {
      rva: 0x0261_DA80,
      ..writer
    }
    .matches(layout)
  );
  assert!(
    !Writer {
      reference: None,
      ..writer
    }
    .matches(layout)
  );
}

#[test]
fn scoped_event_array_span_validates_width_and_descriptor() {
  use vi_core::scoped_event::payload::array_span;

  let mut header = [0; 40];
  header[8..12].copy_from_slice(&3u32.to_le_bytes());
  header[12..16].copy_from_slice(&3u32.to_le_bytes());
  header[16..20].copy_from_slice(&8u32.to_le_bytes());
  header[32..40].copy_from_slice(&0x9988usize.to_le_bytes());
  assert_eq!(array_span(&header, 8, 0x9988), Some(24));
  assert_eq!(array_span(&header, 4, 0x9988), None);
  assert_eq!(array_span(&header, 8, 0x8877), None);
  header[12..16].copy_from_slice(&2u32.to_le_bytes());
  assert_eq!(array_span(&header, 8, 0x9988), None);
}
