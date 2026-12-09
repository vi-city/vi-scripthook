use vi_core::animation_record::{Entry, EntryError, pack};

fn entry(kind: u8) -> Entry {
  Entry {
    target_hash: 0xABCD_1234,
    parameter_hash: 0x9123_5678,
    kind,
  }
}

#[test]
fn animation_record_initializes_the_entire_normalized_entry() {
  let bytes = pack(&[entry(2)]).expect("valid entry");
  assert_eq!(
    bytes[0].0,
    [0x78, 0x56, 0x23, 0x91, 0x34, 0x12, 0xCD, 0xAB, 2, 31, 0, 0]
  );
  assert_eq!(pack(&[entry(5)]), Err(EntryError::Kind(5)));
}

#[test]
fn animation_record_rejects_offsets_that_the_engine_would_truncate() {
  let mut entries = vec![entry(0); 16_384];
  assert!(pack(&entries).is_ok());
  entries.push(entry(4));
  assert_eq!(pack(&entries), Err(EntryError::OffsetOverflow));
}
