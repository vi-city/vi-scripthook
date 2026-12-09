use std::ffi::CString;

use vi_process::{
  memory::{self, Region},
  module,
};

static DATA: [u8; 64] = [7; 64];

#[test]
fn a_static_is_readable_and_inside_the_address_space() {
  let address = DATA.as_ptr() as usize;
  assert!(memory::is_readable(address, DATA.len()));
  assert!(memory::address_space().contains(&address));
  let region = Region::at(address).expect("a static is mapped");
  assert!(region.is_image() && region.is_readable());
  assert!(region.base() <= address && address < region.end());
}

#[test]
fn unmapped_and_overflowing_ranges_are_not_readable() {
  assert!(!memory::is_readable(0x10, 1));
  assert!(!memory::is_readable(usize::MAX - 4, 16));
  // A range that starts in mapped memory and runs far past it.
  assert!(!memory::is_readable(DATA.as_ptr() as usize, 1 << 40));
}

#[test]
fn memory_is_copied_out_and_what_is_not_there_is_refused_without_a_fault() {
  let mut copy = [0; 64];
  assert!(memory::read(DATA.as_ptr() as usize, &mut copy));
  assert_eq!(copy, DATA);
  assert!(!memory::read(0x10, &mut copy));
  // A range that starts in mapped memory and runs past the end of the address space.
  assert!(!memory::read(usize::MAX - 4, &mut copy));
}

#[test]
fn a_module_is_found_by_the_address_of_its_image() {
  let image = Region::at(DATA.as_ptr() as usize)
    .expect("a static is mapped")
    .allocation_base();
  assert_eq!(module::path(image), std::env::current_exe().ok());
  assert_eq!(module::path(0), module::path(image));
}

#[test]
fn exports_resolve_by_name_and_by_ordinal() {
  let system_root = std::env::var_os("SystemRoot").expect("Windows sets SystemRoot");
  let kernel32 = module::load(&std::path::Path::new(&system_root).join("System32").join("kernel32.dll"))
    .expect("kernel32 is always loadable");
  let name = CString::new("GetCurrentProcessId").expect("no NUL in the name");
  assert!(module::export_by_name(kernel32, &name).is_some());
  let missing = CString::new("NoSuchExportOfKernel32").expect("no NUL in the name");
  assert_eq!(module::export_by_name(kernel32, &missing), None);
  assert_eq!(module::export_by_ordinal(kernel32, u16::MAX), None);
}
