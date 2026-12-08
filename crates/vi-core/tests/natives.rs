//! Finding native handlers and reading the hash each reports.

use vi_core::{
  natives::{NativeEntry, handler_hash, scan},
  pe::{DIR_EXCEPTION, DataDirectory, ImageView, PeHeaders, SECTION_EXECUTE, Section},
};

const HASH: u64 = 0x1122_3344_5566_7788;

/// A handler laid out the way the compiler lays out the common case.
fn handler(report: &[u8]) -> Vec<u8> {
  let mut code = vec![
    0x56, // push rsi
    0x57, // push rdi
    0x48, 0x83, 0xEC, 0x28, // sub rsp, 28h
    0x83, 0x79, 0x10, 0x00, // cmp dword ptr [rcx+10h], 0
    0x48, 0x89, 0xCE, // mov rsi, rcx
    0x78, 0x00, // js report (patched below)
  ];
  let body_start = code.len();
  code.extend_from_slice(&[0x48, 0x8B, 0x4E, 0x08]); // mov rcx, [rsi+8]
  code.extend_from_slice(&[0x48, 0x83, 0xC4, 0x28, 0x5F, 0x5E, 0xC3]); // epilogue
  code[body_start - 1] = (code.len() - body_start) as u8;
  code.extend_from_slice(report);
  code.extend_from_slice(&[0xEB, 0x00]); // jmp body (target irrelevant here)
  code
}

fn movabs(rex: u8, opcode: u8) -> Vec<u8> {
  let mut code = vec![rex, opcode];
  code.extend_from_slice(&HASH.to_le_bytes());
  code
}

#[test]
fn reads_the_hash_of_a_typical_handler() {
  // mov rax, [rsi]; mov rcx, HASH; mov [rax], rcx
  let report = [&[0x48, 0x8B, 0x06][..], &movabs(0x48, 0xB9), &[0x48, 0x89, 0x08]].concat();
  let code = handler(&report);
  assert_eq!(handler_hash(&code, code.len()), Some(HASH));
}

#[test]
fn accepts_the_constant_before_the_load_and_extended_registers() {
  // mov r9, HASH; mov rax, [r12]; mov [rax], r9
  let report = [&movabs(0x49, 0xB9)[..], &[0x49, 0x8B, 0x04, 0x24], &[0x4C, 0x89, 0x08]].concat();
  let code = handler(&report);
  assert_eq!(handler_hash(&code, code.len()), Some(HASH));
}

#[test]
fn follows_a_near_jump_to_a_block_outside_the_function() {
  let mut code = vec![0x83, 0x79, 0x10, 0x00, 0x0F, 0x88, 0, 0, 0, 0, 0xC3];
  let function_len = code.len();
  code.resize(0x200, 0xCC);
  let target = code.len();
  code[6..10].copy_from_slice(&((target - 10) as i32).to_le_bytes());
  code.extend_from_slice(&[0x48, 0x8B, 0x01]); // mov rax, [rcx]
  code.extend_from_slice(&movabs(0x48, 0xBA)); // mov rdx, HASH
  code.extend_from_slice(&[0x48, 0x89, 0x10]); // mov [rax], rdx
  assert_eq!(handler_hash(&code, function_len), Some(HASH));
}

#[test]
fn rejects_a_store_through_another_register() {
  // mov rax, [rsi]; mov rcx, HASH; mov [rdx], rcx
  let report = [&[0x48, 0x8B, 0x06][..], &movabs(0x48, 0xB9), &[0x48, 0x89, 0x0A]].concat();
  let code = handler(&report);
  assert_eq!(handler_hash(&code, code.len()), None);
}

#[test]
fn rejects_functions_without_the_argc_test() {
  let report = [&[0x48, 0x8B, 0x06][..], &movabs(0x48, 0xB9), &[0x48, 0x89, 0x08]].concat();
  let mut code = handler(&report);
  code[8] = 0x18; // the test now reads [rcx+18h]
  assert_eq!(handler_hash(&code, code.len()), None);
  // A test of a stack slot is not a test of the context.
  let local = [0x83, 0x7C, 0x24, 0x10, 0x00, 0x78, 0x00];
  assert_eq!(handler_hash(&local, local.len()), None);
  assert_eq!(handler_hash(&[], 0), None);
}

#[test]
fn scan_finds_handlers_with_and_without_unwind_data() {
  // mov rax, [rcx]; mov rdx, HASH; mov [rax], rdx
  let report = [&[0x48, 0x8B, 0x01][..], &movabs(0x48, 0xBA), &[0x48, 0x89, 0x10]].concat();
  // A leaf: cmp dword ptr [rcx+10h], 0; js report; ret; report.
  let leaf = [&[0x83, 0x79, 0x10, 0x00, 0x78, 0x01, 0xC3][..], &report].concat();

  let framed = handler(&[&[0x48, 0x8B, 0x06][..], &movabs(0x48, 0xB9), &[0x48, 0x89, 0x08]].concat());
  let mut text = framed.clone();
  text.resize(0x40, 0xCC);
  text.extend_from_slice(&leaf);
  // The same bytes off a function boundary are not a function.
  text.resize(0x88, 0xCC);
  text.extend_from_slice(&leaf);
  // Nor are they one inside a function with unwind data, whose own test
  // lands on a boundary after a 16-byte prologue.
  text.resize(0xC0, 0xCC);
  text.extend_from_slice(&[0x90; 16]);
  text.extend_from_slice(&leaf);
  let aligned_end = text.len() as u32;

  let mut pdata = Vec::new();
  for value in [
    0x1000u32,
    0x1000 + framed.len() as u32,
    0,
    0x10C0,
    0x1000 + aligned_end,
    0,
  ] {
    pdata.extend_from_slice(&value.to_le_bytes());
  }

  let mut directories = vec![DataDirectory::default(); 16];
  directories[DIR_EXCEPTION] = DataDirectory {
    rva: 0x3000,
    size: pdata.len() as u32,
  };
  let headers = PeHeaders {
    time_date_stamp: 0,
    image_base: 0x1_4000_0000,
    entry_point: 0,
    size_of_image: 0x4000,
    size_of_headers: 0x400,
    directories,
    sections: vec![Section {
      name: ".text".to_owned(),
      rva: 0x1000,
      virtual_size: text.len() as u32,
      raw_offset: 0,
      raw_size: text.len() as u32,
      characteristics: SECTION_EXECUTE,
    }],
  };
  let image = ImageView::from_ranges(headers, vec![(0x1000, &text[..]), (0x3000, &pdata[..])]);

  let scan = scan(&image).unwrap();
  assert_eq!(
    scan.entries,
    [0x1000, 0x1040, 0x10C0].map(|rva| NativeEntry { hash: HASH, rva })
  );
  assert_eq!(scan.functions_examined, 2);
  assert_eq!(scan.by_hash(), Err(HASH));
}
