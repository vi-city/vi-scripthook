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
