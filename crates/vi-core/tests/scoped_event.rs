use vi_core::scoped_event::{Registry, batch};

#[test]
fn scoped_event_reads_require_the_prepared_category_context_and_slot_count() {
  use vi_core::scoped_event::PreparedList;

  let list = PreparedList::new(1, 0x1000, 3).expect("category 1 can contain three events");
  assert!(list.matches(1, 0x1000, 3));
  assert!(!list.matches(4, 0x1000, 3));
  assert!(!list.matches(1, 0x2000, 3));
  assert!(!list.matches(1, 0x1000, 2));
  assert!(
    PreparedList::new(1, 0x1000, 0)
      .expect("empty list")
      .matches(1, 0x1000, 0)
  );
  assert!(PreparedList::new(1, 0x1000, 901).is_none());
  assert!(PreparedList::new(9, 0x1000, 0).is_none());
}

#[test]
fn direct_event_snapshots_include_network_records_and_check_the_writer() {
  use vi_core::scoped_event::payload::{Layout, direct_layout};

  for (hash, vtable, writer, bytes) in [
    (0x1A42_1B89, 0x0618_7370, 0x0220_7B30, 12),
    (0x29C8_C2A6, 0x0618_74C0, 0x0220_8A50, 4),
    (0xB9E4_3EC4, 0x0624_6D70, 0x0220_C860, 8),
    (0xFD51_37A4, 0x0622_42F0, 0x026F_3CB0, 36),
    (0xD72D_7FF2, 0x063A_6980, 0x02F5_93E0, 140),
    (0x545C_9E04, 0x063D_C260, 0x0323_C1F0, 272),
    (0x70B0_3D99, 0x063D_C2D0, 0x02F5_93E0, 140),
  ] {
    assert_eq!(
      direct_layout(hash, vtable, writer),
      Some(Layout { bytes, reference: None })
    );
    assert_eq!(direct_layout(hash ^ 1, vtable, writer), None);
    assert_eq!(direct_layout(hash, vtable, writer ^ 1), None);
  }
}

#[test]
fn scoped_event_inline_text_preserves_content_and_clears_the_unused_tail() {
  use vi_core::scoped_event::payload::clear_unused_payload_bytes;

  let mut bytes = [0xAB; 140];
  bytes[12..16].copy_from_slice(b"abc\0");
  assert_eq!(clear_unused_payload_bytes(0x0618_74C0, &mut bytes), Some(()));
  assert_eq!(bytes[139], 0xAB);
  assert_eq!(clear_unused_payload_bytes(0x063D_C2D0, &mut bytes), Some(()));
  assert_eq!(&bytes[..12], &[0xAB; 12]);
  assert_eq!(&bytes[12..15], b"abc");
  assert_eq!(&bytes[15..], &[0; 125]);
  assert_eq!(clear_unused_payload_bytes(0x063D_C2D0, &mut [0xAB; 140]), None);

  let mut cloud = [0xAB; 140];
  cloud[12] = 0;
  assert_eq!(clear_unused_payload_bytes(0x063A_6980, &mut cloud), Some(()));
  assert_eq!(&cloud[..12], &[0xAB; 12]);
  assert_eq!(&cloud[12..], &[0; 128]);

  let mut presence = [0xAB; 272];
  presence[4..8].copy_from_slice(b"abc\0");
  presence[144..146].copy_from_slice(b"d\0");
  assert_eq!(clear_unused_payload_bytes(0x063D_C260, &mut presence), Some(()));
  assert_eq!(&presence[..4], &[0xAB; 4]);
  assert_eq!(&presence[4..7], b"abc");
  assert_eq!(&presence[7..132], &[0; 125]);
  assert_eq!(&presence[132..144], &[0xAB; 12]);
  assert_eq!(presence[144], b'd');
  assert_eq!(&presence[145..], &[0; 127]);
}

#[test]
fn scoped_event_direct_snapshot_zeros_only_record_padding() {
  use vi_core::scoped_event::payload::{clear_unused_payload_bytes, direct_layout};

  for (hash, vtable, writer, padding) in [
    (0x1A42_1B89, 0x0618_7370, 0x0220_7B30, 1..4),
    (0x8640_7E20, 0x0618_73E0, 0x0220_DE00, 14..16),
    (0x8640_7E20, 0x0618_7450, 0x0220_DE00, 14..16),
    (0x09C1_9B90, 0x0618_7750, 0x0220_7B30, 10..12),
    (0x09C1_9B90, 0x0618_77C0, 0x0220_7B30, 10..12),
    (0xD579_3EAB, 0x0620_E220, 0x0220_C860, 5..8),
    (0xB9E4_3EC4, 0x0624_6D70, 0x0220_C860, 5..8),
  ] {
    let layout = direct_layout(hash, vtable, writer).expect("direct event record");
    let mut bytes: Vec<_> = (1..=layout.bytes as u8).collect();
    let mut expected = bytes.clone();
    expected[padding.clone()].fill(0);
    assert_eq!(clear_unused_payload_bytes(vtable, &mut bytes[..padding.end - 1]), None);
    assert_eq!(clear_unused_payload_bytes(vtable, &mut bytes), Some(()));
    assert_eq!(bytes, expected);
  }
}

#[test]
fn scoped_event_record_alignment_is_cleared_for_both_class_variants() {
  use vi_core::scoped_event::payload::{clear_unused_payload_bytes, direct_layout};

  for (vtable, writer) in [(0x0622_5D30, 0x026F_44C0), (0x062B_7BD0, 0x026F_4810)] {
    let layout = direct_layout(0x9D8E_CCC2, vtable, writer).expect("engine record");
    let mut bytes = vec![0xAB; usize::from(layout.bytes)];
    assert_eq!(clear_unused_payload_bytes(vtable, &mut bytes), Some(()));
    assert_eq!(&bytes[..33], &[0xAB; 33]);
    assert_eq!(&bytes[33..36], &[0; 3]);
    assert_eq!(&bytes[36..], &[0xAB; 4]);
  }
  for vtable in [0x0623_1790, 0x062C_2000] {
    let layout = direct_layout(0x61A6_74E4, vtable, 0x026D_FFA0).expect("engine record");
    let mut bytes = vec![0xAB; usize::from(layout.bytes)];
    assert_eq!(clear_unused_payload_bytes(vtable, &mut bytes), Some(()));
    assert_eq!(&bytes[..45], &[0xAB; 45]);
    assert_eq!(&bytes[45..], &[0; 3]);
  }
  for (vtable, writer) in [(0x0651_D600, 0x026F_4BD0), (0x0651_DA70, 0x0255_0C70)] {
    let layout = direct_layout(0xED53_F1A6, vtable, writer).expect("engine record");
    let mut bytes = vec![0xAB; usize::from(layout.bytes)];
    assert_eq!(clear_unused_payload_bytes(vtable, &mut bytes), Some(()));
    assert_eq!(&bytes[..60], &[0xAB; 60]);
    assert_eq!(&bytes[60..64], &[0; 4]);
    assert_eq!(&bytes[64..92], &[0xAB; 28]);
    assert_eq!(&bytes[92..96], &[0; 4]);
    assert_eq!(&bytes[96..120], &[0xAB; 24]);
    assert_eq!(&bytes[120..], &[0; 8]);
  }
}

#[test]
fn category_four_reads_verified_sent_and_subscribed_event_types() {
  use vi_core::scoped_event::payload::{Layout, network_event_bytes, queued_layout, queued_payload_bytes};

  let lookup = |hash| queued_layout(hash, 0x0620_DFE0, 0x026E_6B70);
  assert_eq!(
    lookup(0xA50E_1864),
    Some(Layout {
      bytes: 8,
      reference: None
    })
  );
  assert_eq!(
    lookup(0x484F_7D53),
    Some(Layout {
      bytes: 220,
      reference: None
    })
  );
  assert!(lookup(0).is_none());
  assert!(queued_layout(0x484F_7D53, 0x0620_DFE0, 0x026E_6B71).is_none());
  let subscribed = 0x0034_034B;
  assert_eq!(
    lookup(subscribed),
    Some(Layout {
      bytes: 8,
      reference: None
    })
  );
  assert_eq!(queued_payload_bytes(subscribed), None);
  assert_eq!(network_event_bytes(subscribed), None);
}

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
  use vi_core::scoped_event::payload::{ReferenceKind, Span, Writer, indexed_layout};

  let layout = indexed_layout(637, 0x00FF_FB9C).expect("heat trace payload");
  let reference = layout.reference.expect("array field");
  assert_eq!(layout.bytes, 24);
  assert_eq!(reference.offset, 16);
  assert_eq!(reference.kind, ReferenceKind::Array64);
  let writer = Writer {
    rva: 0x0270_7540,
    span: Span::Exact(24),
    reference: Some(ReferenceKind::Array64),
  };
  assert!(writer.matches(layout));
  assert!(
    !Writer {
      span: Span::Exact(32),
      ..writer
    }
    .matches(layout)
  );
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

#[test]
fn scoped_event_status_only_writers_do_not_produce_managed_payloads() {
  use vi_core::scoped_event::payload::{Span, Writer, indexed_layout};

  let downed = indexed_layout(59, 0xAA6D_2DC0).expect("downed event payload");
  let heat_trace = indexed_layout(637, 0x00FF_FB9C).expect("heat trace payload");
  assert_eq!(downed.bytes, 128);
  let writer = Writer {
    rva: 0x0000_4810,
    span: Span::NoWrite(0),
    reference: None,
  };
  assert!(writer.matches(downed));
  assert!(!writer.matches(heat_trace));
  assert!(
    !Writer {
      span: Span::NoWrite(3),
      ..writer
    }
    .matches(downed)
  );
}

#[test]
fn scoped_event_direct_hash_also_requires_the_constructed_class_and_writer() {
  use vi_core::scoped_event::payload::direct_layout;

  let layout = direct_layout(0xE760_0E05, 0x0622_58D0, 0x026F_40D0).expect("outside range payload");
  assert_eq!(layout.bytes, 20);
  assert!(layout.reference.is_none());
  assert!(direct_layout(0xE760_0E05, 0x0622_5470, 0x026F_40D0).is_none());
  assert!(direct_layout(0xE760_0E04, 0x0622_58D0, 0x026F_40D0).is_none());
  assert!(direct_layout(0xE760_0E05, 0x0622_58D0, 0x026F_4090).is_none());
}

#[test]
fn scoped_event_class_layouts_cover_verified_entity_records_without_script_descriptors() {
  use vi_core::scoped_event::payload::{Layout, direct_layout, indexed_layout};

  assert_eq!(indexed_layout(667, 0x933B_9CEF), None);
  assert_eq!(
    direct_layout(0x933B_9CEF, 0x0622_2830, 0x026F_31C0),
    Some(Layout {
      bytes: 36,
      reference: None
    })
  );
  assert_eq!(direct_layout(0xA62B_9EBA, 0x062A_8CA0, 0x0271_3D70), None);
  assert_eq!(direct_layout(0xC931_881D, 0x062B_6970, 0x026E_6FC0), None);
}

#[test]
fn scoped_event_queue_uses_the_verified_script_type_size_inside_the_live_limit() {
  use vi_core::scoped_event::payload::{Layout, Span, Writer, queued_layout};

  let writer = Writer {
    rva: 0x026E_6B70,
    span: Span::AtMost(432),
    reference: None,
  };
  let joining = queued_layout(0x88B9_994B, 0x0620_DFE0, writer.rva).expect("player join event");
  assert_eq!(joining.bytes, 240);
  assert!(writer.matches(joining));
  assert!(!writer.matches(Layout { bytes: 433, ..joining }));
  assert!(queued_layout(0x9844_A6ED, 0x0620_DFE0, writer.rva).is_none());
  assert!(queued_layout(0x88B9_994B, 0x0620_DFE0, 0x0261_DA80).is_none());
}
