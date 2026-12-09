use vi_core::script_table::{Column, PAGE_BYTES, RowLocation, TableKey};

fn word(page: &mut [u8], at: usize, value: u16) {
  page[at..at + 2].copy_from_slice(&value.to_le_bytes());
}

fn dword(page: &mut [u8], at: usize, value: u32) {
  page[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn attribute(id: u32, width: u32, start: u32) -> u32 {
  id | (width << 12) | ((start >> 6) << 24)
}

#[test]
fn resolves_a_live_key_through_an_outer_row_to_a_component_page() {
  let mut outer = [0; PAGE_BYTES];
  word(&mut outer, 0, 0x80);
  word(&mut outer, 8, 3);
  word(&mut outer, 0x0C, 1);
  word(&mut outer, 0x0E, 2);
  word(&mut outer, 0x10, 0);
  dword(&mut outer, 0x40, attribute(1, 4, 0x100));
  dword(&mut outer, 0x84, (2 << 20) | 7);
  word(&mut outer, 0x110, 12);
  word(&mut outer, 0x112, 1);

  let key = TableKey::from_cell((9 << 48) | (7 << 32) | (1 << 16) | 3).unwrap();
  assert_eq!(key.page(), 3);
  assert!(key.matches_page_flags((9 << 1) | 1));
  assert!(!key.matches_page_flags(9 << 1));
  assert!(!key.matches_page_flags((8 << 1) | 1));
  assert_eq!(key.location(&outer), Some(RowLocation { page: 12, row: 1 }));
  dword(&mut outer, 0x84, (2 << 20) | 8);
  assert_eq!(key.location(&outer), None);
  dword(&mut outer, 0x84, (3 << 20) | 7);
  assert_eq!(key.location(&outer), None);
}

#[test]
fn refuses_an_element_that_would_cross_its_component_row() {
  let mut page = [0; PAGE_BYTES];
  word(&mut page, 0, 0x80);
  word(&mut page, 8, 4);
  word(&mut page, 0x0C, 2);
  word(&mut page, 0x0E, 3);
  word(&mut page, 0x10, 1);
  dword(&mut page, 0x40, attribute(12, 16, 0x100));
  dword(&mut page, 0x44, attribute(27, 16, 0x140));
  dword(&mut page, 0x88, 1 << 20);
  let row = RowLocation { page: 12, row: 2 };
  assert_eq!(row.entry(&page, 12, 16, 0, 12), Some(0x110..0x11C));
  assert_eq!(row.entry(&page, 12, 16, 1, 12), None);
  assert_eq!(row.entry(&page, 27, 16, 2, 12), Some(0x190..0x19C));
  assert_eq!(row.entry(&page, 27, 16, 3, 12), None);
  assert_eq!(row.entry(&page, 27, 16, u32::MAX, 12), None);
  assert_eq!(row.entry(&page, 27, 16, 0, 17), None);
  assert_eq!(row.entry(&page, 27, 8, 0, 8), None);
  assert_eq!(row.entry(&page, 28, 16, 0, 16), None);
  dword(&mut page, 0x44, attribute(27, 16, 0x3FC0));
  assert_eq!(row.entry(&page, 27, 16, 0, 12), None);
}

#[test]
fn sparse_page_checks_the_mask_of_the_resolved_physical_row() {
  let mut page = [0; PAGE_BYTES];
  word(&mut page, 0, 0x80);
  word(&mut page, 8, 2);
  word(&mut page, 0x0C, 3);
  word(&mut page, 0x10, 3);
  dword(&mut page, 0x40, attribute(3, 8, 0x100));
  dword(&mut page, 0x44, attribute(12, 4, 0x140));
  dword(&mut page, 0x48, attribute(27, 8, 0x180));
  dword(&mut page, 0x80, 1 << 20);
  let row = RowLocation { page: 12, row: 0 };
  let mask = Column { id: 3, stride: 8 };
  page[0x30] = 1;
  page[0x100] = 1 << 1;
  page[0x108] = 1 << 2;
  assert!(!row.present(&page, 12, Some(mask)));
  assert!(row.present(&page, 27, Some(mask)));
  assert!(!row.present(&page, 27, None));
  page[0x30] = 0;
  assert!(row.present(&page, 12, None));
}
