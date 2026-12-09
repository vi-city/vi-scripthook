use vi_core::{
  pattern::PatternError,
  pe::{ImageView, PeHeaders, SECTION_EXECUTE, Section},
  places::{At, Place, PlaceError, Why},
  vm::VmError,
};

const TEXT: u32 = 0x1000;
const IMAGE: u32 = 0x10_0000;

fn image(text: &[u8]) -> ImageView<'_> {
  let headers = PeHeaders {
    time_date_stamp: 0,
    image_base: 0x1_4000_0000,
    entry_point: 0,
    size_of_image: IMAGE,
    size_of_headers: 0x400,
    directories: Vec::new(),
    sections: vec![Section {
      name: ".text".to_owned(),
      rva: TEXT,
      virtual_size: text.len() as u32,
      raw_offset: 0,
      raw_size: text.len() as u32,
      characteristics: SECTION_EXECUTE,
    }],
  };
  ImageView::from_ranges(headers, vec![(TEXT, text)])
}

/// `int3`s, then at 0x40: `push rsi; sub rsp, 20h; lea rcx, [rip + distance]; call +0x10; ret`.
fn code(distance: i32) -> Vec<u8> {
  let mut text = vec![0xCC; 0x40];
  text.extend([0x56, 0x48, 0x83, 0xEC, 0x20, 0x48, 0x8D, 0x0D]);
  text.extend(distance.to_le_bytes());
  text.extend([0xE8, 0x10, 0x00, 0x00, 0x00, 0xC3]);
  text.extend([0xCC; 0x40]);
  text
}

const FUNCTION: &str = "56 48 83 EC 20 48 8D 0D ?? ?? ?? ?? E8";

fn why(place: &Place, text: &[u8]) -> Why {
  place.find(&image(text)).expect_err("not found").why
}

#[test]
fn a_place_is_where_its_pattern_is_or_so_far_into_it() {
  let text = code(0x2000);
  let start = Place::at_start("the function", FUNCTION);
  assert_eq!(start.find(&image(&text)), Ok(TEXT + 0x40));

  let inside = Place {
    name: "the call",
    pattern: FUNCTION,
    at: At::Offset(12),
  };
  assert_eq!(inside.find(&image(&text)), Ok(TEXT + 0x4C));
}

#[test]
fn a_place_is_where_an_instruction_of_its_pattern_leads() {
  // The `lea` ends 12 bytes into the pattern, and its distance is the four bytes before that.
  let named = Place {
    name: "the data",
    pattern: FUNCTION,
    at: At::Target { operand: 8, end: 12 },
  };
  assert_eq!(named.find(&image(&code(0x2000))), Ok(TEXT + 0x4C + 0x2000));
  // A distance is signed: what is named may be before the code.
  assert_eq!(named.find(&image(&code(-0x800))), Ok(TEXT + 0x4C - 0x800));

  // The call ends 17 bytes in, and leads 0x10 past its end.
  let called = Place {
    name: "the callee",
    pattern: "56 48 83 EC 20 48 8D 0D ?? ?? ?? ?? E8 ?? ?? ?? ?? C3",
    at: At::Target { operand: 13, end: 17 },
  };
  assert_eq!(called.find(&image(&code(0))), Ok(TEXT + 0x51 + 0x10));
}

#[test]
fn a_place_that_is_not_one_spot_of_the_image_is_not_found() {
  let place = Place::at_start("the function", FUNCTION);
  assert_eq!(why(&place, &[0xCC; 0x100]), Why::Search(VmError::NotFound));

  let mut twice = code(0x2000);
  twice.extend(code(0x3000));
  let second = TEXT + 0x40 + code(0).len() as u32;
  assert_eq!(
    why(&place, &twice),
    Why::Search(VmError::Ambiguous(vec![TEXT + 0x40, second]))
  );

  // What the code leads to must be in the image: before it and past it are not.
  let named = Place {
    name: "the data",
    pattern: FUNCTION,
    at: At::Target { operand: 8, end: 12 },
  };
  assert_eq!(why(&named, &code(-0x10_0000)), Why::Outside);
  assert_eq!(why(&named, &code(IMAGE as i32)), Why::Outside);

  let bad = Place::at_start("no pattern", "56 4G");
  assert_eq!(why(&bad, &code(0)), Why::Pattern(PatternError::Word("4G".to_owned())));
  let error = PlaceError {
    place: "the data",
    why: Why::Outside,
  };
  assert_eq!(error.to_string(), "the data: its code leads out of the image");
}
