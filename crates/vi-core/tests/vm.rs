use vi_core::{
  pattern::{Pattern, PatternError},
  pe::{ImageView, PeHeaders, SECTION_EXECUTE, Section},
  vm::{self, VmError},
};

const TEXT: u32 = 0x1000;

fn image(text: &[u8]) -> ImageView<'_> {
  let headers = PeHeaders {
    time_date_stamp: 0,
    image_base: 0x1_4000_0000,
    entry_point: 0,
    size_of_image: 0x10_0000,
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

/// The code a pattern describes, with `fill` where it says `??`.
fn code_of(pattern: &str, fill: u8) -> Vec<u8> {
  pattern
    .split_whitespace()
    .map(|word| {
      if word == "??" {
        fill
      } else {
        u8::from_str_radix(word, 16).expect("hex")
      }
    })
    .collect()
}

fn dispatch_code(fill: u8) -> Vec<u8> {
  code_of(vm::DISPATCH, fill)
}

#[test]
fn a_pattern_matches_any_byte_where_it_says_so() {
  let pattern = Pattern::parse("41 ?? 57").expect("well formed");
  assert_eq!(pattern.len(), 3);
  let haystack = [0x41, 0x41, 0x00, 0x57, 0x41, 0xFF, 0x57, 0x41, 0x01];
  assert_eq!(pattern.find_all(&haystack).collect::<Vec<_>>(), [1, 4]);
  assert!(pattern.find_all(&[0x41, 0x00]).next().is_none(), "too short to hold it");
}

#[test]
fn a_pattern_may_start_with_any_byte() {
  let pattern = Pattern::parse("?? ?? 90 C3").expect("well formed");
  assert_eq!(
    pattern
      .find_all(&[0x90, 0xC3, 0x01, 0x02, 0x90, 0xC3])
      .collect::<Vec<_>>(),
    [2]
  );
}

#[test]
fn a_pattern_that_is_not_one_is_refused() {
  assert_eq!(Pattern::parse("41 5"), Err(PatternError::Word("5".to_owned())));
  assert_eq!(Pattern::parse("41 GG"), Err(PatternError::Word("GG".to_owned())));
  assert_eq!(Pattern::parse("?? ??"), Err(PatternError::NoKnownByte));
  assert_eq!(Pattern::parse(""), Err(PatternError::NoKnownByte));
}

#[test]
fn the_dispatch_function_is_found_once_and_only_once() {
  let mut text = vec![0xCC; 0x40];
  text.extend(dispatch_code(0x27));
  assert_eq!(vm::dispatch(&image(&text)), Ok(TEXT + 0x40));

  text.extend([0xCC; 3]);
  text.extend(dispatch_code(0x00));
  let second = TEXT + 0x40 + dispatch_code(0).len() as u32 + 3;
  assert_eq!(
    vm::dispatch(&image(&text)),
    Err(VmError::Ambiguous(vec![TEXT + 0x40, second]))
  );

  assert_eq!(vm::dispatch(&image(&[0xCC; 0x100])), Err(VmError::NotFound));
}

/// `GET_FRAME_COUNT`'s handler at `TEXT`, as on build 1.0.2.1: the `argc` test, then a call of the reader, which is
/// `mov eax, [rip+disp]; ret`, at `TEXT + 0x40`.
fn frame_count_code(reader: &[u8]) -> Vec<u8> {
  let mut text = vec![
    0x56, 0x48, 0x83, 0xEC, 0x20, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, 0x14,
  ];
  let after_call = text.len() as i32 + 5;
  text.push(0xE8);
  text.extend((0x40 - after_call).to_le_bytes());
  text.resize(0x40, 0xCC);
  text.extend(reader);
  text.resize(0x60, 0xCC);
  text
}

#[test]
fn the_frame_counter_is_where_the_handlers_reader_reads() {
  // 0x40 + 6 + 0x100 = 0x146 past the start of the section.
  let text = frame_count_code(&[0x8B, 0x05, 0x00, 0x01, 0x00, 0x00, 0xC3]);
  assert_eq!(vm::frame_counter(&image(&text), TEXT), Ok(TEXT + 0x146));
}

#[test]
fn a_reader_that_is_not_one_gives_no_counter() {
  let text = frame_count_code(&[0x8B, 0x05, 0x00, 0x01, 0x00, 0x00, 0x90]);
  assert_eq!(vm::frame_counter(&image(&text), TEXT), Err(VmError::NotFound));
  let text = frame_count_code(&[0x8B, 0x0D, 0x00, 0x01, 0x00, 0x00, 0xC3]);
  assert_eq!(vm::frame_counter(&image(&text), TEXT), Err(VmError::NotFound));
}
