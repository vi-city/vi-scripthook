//! `unsafe`: reuses the localized writer's read-only lookup before forwarding its call.

#![allow(unsafe_code)]

use std::{
  ffi::{CStr, c_char, c_void},
  mem, panic,
  sync::OnceLock,
};

use vi_core::{pe::ImageView, vm};
use vi_natives::{capture_network_group_text, with_network_group_items};

use crate::managed_text::{Hook, create};

type LocalizedWriter = unsafe extern "win64" fn(*mut u64, *const u8, u32, u32) -> u8;
type ItemBuilder = unsafe extern "win64" fn(*mut u64, *const u8) -> u64;
type FindProperty = unsafe extern "win64" fn(*const u8, u16, u32) -> *const u8;

static WRITER: Hook<LocalizedWriter> = Hook::new();
static ITEMS: Hook<ItemBuilder> = Hook::new();
static FIND_PROPERTY: OnceLock<FindProperty> = OnceLock::new();

pub(crate) fn available() -> bool {
  WRITER.is_enabled() && ITEMS.is_enabled()
}

pub(crate) fn install(base: usize, image: &ImageView<'_>) {
  let Some(rvas) = vm::network_group_text(image) else {
    tracing::warn!("network entry group text routines are unavailable on this image");
    return;
  };
  // SAFETY: the read-only lookup was verified in this image, which stays mapped throughout runtime.
  let find = unsafe { mem::transmute::<usize, FindProperty>(base + rvas.find_property as usize) };
  if FIND_PROPERTY.set(find).is_err() {
    tracing::warn!("network entry group property lookup is already registered");
    return;
  }
  // SAFETY: the image verifies both function addresses and their respective ABIs.
  unsafe { install_hooks(base, &rvas) };
}

/// # Safety
/// `base` and the RVAs identify the verified routines in the mapped image.
unsafe fn install_hooks(base: usize, rvas: &vm::NetworkGroupTextRvas) {
  let writer = (base + rvas.localized_writer as usize) as *mut c_void;
  let writer_name = "network entry group localized text";
  // SAFETY: the writer and its detour share the verified ABI.
  if let Some(trampoline) = unsafe { create(writer, localized as LocalizedWriter as *mut c_void, writer_name) } {
    // SAFETY: the trampoline leads to the verified localized writer.
    let original = unsafe { mem::transmute::<*mut c_void, LocalizedWriter>(trampoline) };
    // SAFETY: the target and trampoline came from the same hook.
    unsafe { WRITER.enable(writer, original, writer_name) };
  }
  let items = (base + rvas.item_builder as usize) as *mut c_void;
  let items_name = "network entry group item builder";
  // SAFETY: the builder and its detour share the verified ABI.
  if let Some(trampoline) = unsafe { create(items, item_builder as ItemBuilder as *mut c_void, items_name) } {
    // SAFETY: the trampoline leads to the verified item builder.
    let original = unsafe { mem::transmute::<*mut c_void, ItemBuilder>(trampoline) };
    // SAFETY: the target and trampoline came from the same hook.
    unsafe { ITEMS.enable(items, original, items_name) };
  }
}

unsafe extern "win64" fn item_builder(destination: *mut u64, entry: *const u8) -> u64 {
  let Some(original) = ITEMS.original() else { return 0 };
  // SAFETY: forwards the call through the same helper before the binder releases the entry.
  with_network_group_items(destination as u64, || unsafe { original(destination, entry) })
}

unsafe extern "win64" fn localized(destination: *mut u64, entries: *const u8, count: u32, tag: u32) -> u8 {
  let Some(original) = WRITER.original() else { return 0 };
  if panic::catch_unwind(|| {
    capture_network_group_text(destination as u64, tag, || {
      // SAFETY: the original caller holds the property table live until the writer returns.
      unsafe { copy_source(entries, count as u16, tag) }
    });
  })
  .is_err()
  {
    tracing::error!("capturing localized native text panicked");
  }
  // SAFETY: passes the original arguments untouched.
  unsafe { original(destination, entries, count, tag) }
}

/// # Safety
/// The original writer is about to use this live property table and its contents on the current thread.
unsafe fn copy_source(entries: *const u8, count: u16, tag: u32) -> String {
  let find = FIND_PROPERTY
    .get()
    .expect("the property lookup is installed before the hook");
  // SAFETY: the game writer uses the same read-only lookup with these exact parameters.
  let property = unsafe { find(entries, count, tag) };
  if property.is_null() {
    return String::new();
  }
  // SAFETY: 0x14323DC10 reads the inline marker and the source from this same live short-string record.
  let (marker, length, heap) = unsafe {
    (
      property.add(15).cast::<i8>().read(),
      property.add(8).cast::<u16>().read_unaligned(),
      property.cast::<*const u8>().read_unaligned(),
    )
  };
  let (source, length) = if marker < 0 {
    (property, (marker as u8 & 0x7f) as usize)
  } else {
    (heap, usize::from(length))
  };
  if source.is_null() || length == 0 {
    return String::new();
  }
  // SAFETY: the game's string representation holds a terminated source in the live entry.
  unsafe { CStr::from_ptr(source.cast::<c_char>()) }
    .to_string_lossy()
    .into_owned()
}
