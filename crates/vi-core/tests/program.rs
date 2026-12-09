use vi_core::program::{self, Calls, Library};

const IN_FILE: u64 = 0x5000_0000;
/// Handlers past the image's base, as the program is told of them.
const CALLS: Calls = Calls {
  can_be_paused: 0x03E8_2970,
  each_frame: 0x03DD_F310,
  tick: 0x0B10_2000,
};

fn library() -> Library {
  Library {
    number: 0x1234_5678,
    layout: 0xAABB_CCDD,
    types: 300,
    // Seventy cells: two words of bits.
    globals: 560,
    globals_align: 16,
    references: vec![0b1010, 1 << 5],
  }
}

fn u32_at(file: &[u8], at: usize) -> u32 {
  u32::from_le_bytes(file[at..at + 4].try_into().expect("four bytes"))
}

fn u64_at(file: &[u8], at: usize) -> u64 {
  u64::from_le_bytes(file[at..at + 8].try_into().expect("eight bytes"))
}

/// Where the pointer at `at` leads in the file.
fn pointed(file: &[u8], at: usize) -> usize {
  let pointer = u64_at(file, at);
  assert_eq!(pointer >> 28, 5, "the pointer at {at:#X} is one into the file");
  let to = (pointer - IN_FILE) as usize;
  assert!(to < file.len(), "the pointer at {at:#X} leads into the file");
  to
}

#[test]
fn a_programs_number_is_the_hash_of_its_name_in_lower_case() {
  // `ActivityPoint`, as the game's own file of it says.
  assert_eq!(program::number("ActivityPoint"), 0x9751_CAA8);
  assert_eq!(program::number("activitypoint"), 0x9751_CAA8);
}

#[test]
fn the_header_says_which_program_it_is_and_points_into_the_file() {
  let file = program::host("vi_scripthook_host", &library(), CALLS);
  let number = program::number("vi_scripthook_host");

  assert_eq!(file.len() % 16, 0);
  assert_eq!(u32_at(&file, 0x10), number);
  assert_eq!(
    [u32_at(&file, 0x18), u32_at(&file, 0x1C), u32_at(&file, 0x20)],
    [0x6F, 0xEADB_CE67, 0x5936_CAB2]
  );
  // What the game takes its image's base from: turned back, it is the number mixed with the key.
  assert_eq!(u32_at(&file, 0x24).rotate_right(12) ^ number, 0x01D1_09B0);
  // No types of its own, and nothing to run when a thread starts.
  assert_eq!(
    (u32_at(&file, 0x28), u32_at(&file, 0x2C), u64_at(&file, 0x30)),
    (0, 0, 0)
  );
  assert_eq!(
    (u32_at(&file, 0xBC), u32_at(&file, 0xC0), u32_at(&file, 0xC4)),
    (u32::MAX, u32::MAX, 1)
  );
  for at in program::POINTERS {
    pointed(&file, at);
  }
}

/// The code as the interpreter reads it: an opcode times 0x3315, and each byte of its operands unmasked and times
/// 0x6D. `widths` are how many bytes of operands each opcode of the program has.
fn decoded(code: &[u8]) -> Vec<(u16, Vec<u8>)> {
  const MASK: [u8; 6] = [0x85, 0x94, 0xA7, 0xB6, 0xC1, 0xD0];
  let mut at = 0;
  let mut instructions = Vec::new();
  while at < code.len() {
    let opcode = u16::from_le_bytes([code[at], code[at + 1]]).wrapping_mul(0x3315);
    let width = match opcode {
      0x021 | 0x090 => 0,
      0x16F => 2,
      0x07E => 5,
      0x08B => 6,
      other => panic!("an opcode the program is not made of: {other:#05X}"),
    };
    let operands = code[at + 2..at + 2 + width]
      .iter()
      .zip(MASK)
      .map(|(byte, mask)| (byte ^ mask).wrapping_mul(0x6D))
      .collect();
    instructions.push((opcode, operands));
    at += 2 + width;
  }
  instructions
}

#[test]
fn the_entry_has_the_thread_called_each_frame_with_the_function_that_calls_the_scripthook() {
  let file = program::host("vi_scripthook_host", &library(), CALLS);

  assert_eq!(u32_at(&file, 0xC8), 1);
  let entry = pointed(&file, 0x100);
  // The hash of its name, where its code is, how many values it takes.
  assert_eq!(
    [u32_at(&file, entry), u32_at(&file, entry + 4), u32_at(&file, entry + 8)],
    [0, 0, 0]
  );

  let code = pointed(&file, 0xE8);
  let code = &file[code..code + u32_at(&file, 0xF8) as usize];
  let handler = |rva: u32, takes: u8| [rva.to_le_bytes().as_slice(), &[takes, 0]].concat();
  assert_eq!(
    decoded(code),
    [
      // Not to be paused: a zero, and the command that takes it.
      (0x021, vec![]),
      (0x08B, handler(CALLS.can_be_paused, 1)),
      // No target, the function 33 bytes in, a delegate of the two, and the command that takes it.
      (0x021, vec![]),
      (0x07E, vec![0, 33, 0, 0, 0]),
      (0x16F, vec![0, 2]),
      (0x08B, handler(CALLS.each_frame, 1)),
      (0x090, vec![]),
      // That function: the scripthook's, with nothing passed, and back.
      (0x08B, handler(CALLS.tick, 0)),
      (0x090, vec![]),
    ]
  );
}

#[test]
fn a_jump_goes_on_at_the_address_it_is_made_for() {
  // mov rax, 0x1122334455667788; jmp rax
  assert_eq!(
    program::jump(0x1122_3344_5566_7788),
    [0x48, 0xB8, 0x88, 0x77, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11, 0xFF, 0xE0]
  );
}

#[test]
fn the_librarys_types_and_globals_follow_the_programs_own_of_which_there_are_none() {
  let library = library();
  let file = program::host("vi_scripthook_host", &library, CALLS);

  assert_eq!((u32_at(&file, 0x140), u32_at(&file, 0x144)), (2, 2));
  let rows = pointed(&file, 0x148);
  assert_eq!(
    file[rows..rows + 24],
    [0; 24],
    "the program's own row is the game's to fill"
  );
  let row = rows + 24;
  assert_eq!(u64_at(&file, row), u64::from(library.layout));
  assert_eq!(
    [
      u32_at(&file, row + 8),
      u32_at(&file, row + 12),
      u32_at(&file, row + 16),
      u32_at(&file, row + 20)
    ],
    [library.number, 0, 0, library.types]
  );

  // The globals of a thread are the library's, with the bit of each cell that holds a reference.
  assert_eq!(
    (u32_at(&file, 0x118), u32_at(&file, 0x11C), u32_at(&file, 0x120)),
    (560, 0, 16)
  );
  assert_eq!(u32_at(&file, 0x110), 0x192);
  let pool = pointed(&file, 0xF0);
  let bitmap = pool + u32_at(&file, 0x124) as usize;
  assert_eq!([u64_at(&file, bitmap), u64_at(&file, bitmap + 8)], [0b1010, 1 << 5]);
  assert_eq!(u32_at(&file, 0xFC) as usize, bitmap + 16 - pool);
  // The order the programs taken from are set up in: the one row, less one.
  let order = pool + u32_at(&file, 0x130) as usize;
  assert_eq!(u16::from_le_bytes([file[order], file[order + 1]]), 0);
}

#[test]
fn a_library_without_globals_leaves_the_program_without_a_bitmap() {
  let library = Library {
    globals: 0,
    globals_align: 0,
    references: Vec::new(),
    ..library()
  };
  let file = program::host("vi_scripthook_host", &library, CALLS);

  assert_eq!(
    (u32_at(&file, 0x110), u32_at(&file, 0x118), u32_at(&file, 0x124)),
    (0x190, 0, 0)
  );
  assert_eq!(u32_at(&file, 0x120), 8);
}

#[test]
fn a_placed_program_points_into_its_own_memory_and_lists_no_blocks() {
  let file = program::host("vi_scripthook_host", &library(), CALLS);
  let placed = program::placed(file.clone(), 0x7FF6_0000_1000, 0x7FF7_0654_FD08);

  assert_eq!(placed.len(), file.len());
  assert_eq!(u64_at(&placed, 0), 0x7FF7_0654_FD08);
  assert_eq!(u64_at(&placed, 0x08), 0, "what the game would free");
  for at in [0xE8, 0xF0, 0x100, 0x148] {
    assert_eq!(u64_at(&placed, at), 0x7FF6_0000_1000 + pointed(&file, at) as u64);
  }
  // Nothing but the pointers changes.
  assert_eq!(placed[0x10..0xE8], file[0x10..0xE8]);
  assert_eq!(placed[0x150..], file[0x150..]);
}
