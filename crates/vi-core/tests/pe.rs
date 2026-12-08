//! Reading PE headers and addressing an image by RVA.

use vi_core::pe::{ImageView, PeError, PeHeaders};

#[test]
fn rejects_non_pe_data() {
  assert_eq!(PeHeaders::parse(b""), Err(PeError::Truncated));
  assert_eq!(PeHeaders::parse(&[0u8; 64]), Err(PeError::NotMz));
  let mut mz = vec![0u8; 0x80];
  mz[..2].copy_from_slice(b"MZ");
  mz[0x3C] = 0x40;
  assert_eq!(PeHeaders::parse(&mz), Err(PeError::NotPe));
}

#[test]
fn slices_resolve_within_their_range_only() {
  let headers = PeHeaders {
    time_date_stamp: 0,
    image_base: 0,
    entry_point: 0,
    size_of_image: 0x3000,
    size_of_headers: 0,
    directories: Vec::new(),
    sections: Vec::new(),
  };
  let low = [1u8, 2, 3, 4];
  let high = [9u8, 8];
  let view = ImageView::from_ranges(headers, vec![(0x2000, &high[..]), (0x1000, &low[..])]);
  assert_eq!(view.slice_from(0x1001), Some(&low[1..]));
  assert_eq!(view.slice(0x1000, 4), Some(&low[..]));
  assert_eq!(view.slice(0x1002, 3), None);
  assert_eq!(view.slice_from(0x1004), None);
  assert_eq!(view.slice_from(0xFFF), None);
  assert_eq!(view.slice_from(0x2001), Some(&high[1..]));
}
