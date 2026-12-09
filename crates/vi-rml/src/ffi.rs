//! The functions of `cpp/vi_rml.h`, as Rust calls them. Kept true to that file by hand: it says what each does.
#![allow(unsafe_code)] // the declarations of functions written in C++

use std::ffi::{c_char, c_void};

/// An instance, which only the C++ side looks into.
#[repr(C)]
pub struct ViRml {
  _opaque: [u8; 0],
}

/// Where an instance's frames wait to be laid over the frames of the program it lives in.
#[repr(C)]
pub struct Frames {
  _opaque: [u8; 0],
}

#[repr(C)]
#[derive(Default)]
pub struct Presented {
  pub width: i32,
  pub height: i32,
  pub format: u32,
  pub drew: i32,
  pub adapter: i64,
}

pub type Log = extern "C" fn(user: *mut c_void, level: i32, message: *const c_char, length: usize);

#[repr(C)]
pub struct Options {
  pub width: i32,
  pub height: i32,
  pub window: *mut c_void,
  pub software: i32,
  pub frames: *mut Frames,
  pub adapter: i64,
  pub log: Option<Log>,
  pub log_user: *mut c_void,
}

pub const OK: i32 = 0;
pub const BUSY: i32 = 1;
pub const GRAPHICS: i32 = 2;
pub const NOT_FOUND: i32 = 4;
pub const LATER: i32 = 6;
pub const FOREIGN: i32 = 7;

unsafe extern "C" {
  pub fn vi_rml_frames_create() -> *mut Frames;
  pub fn vi_rml_frames_present(
    frames: *mut Frames,
    swap_chain: *mut c_void,
    presented: *mut Presented,
    hresult: *mut i32,
  ) -> i32;
  pub fn vi_rml_present_functions(present: *mut *mut c_void, present1: *mut *mut c_void, hresult: *mut i32) -> i32;
  pub fn vi_rml_create(options: *const Options, out: *mut *mut ViRml, hresult: *mut i32) -> i32;
  pub fn vi_rml_destroy(ui: *mut ViRml);
  pub fn vi_rml_resize(ui: *mut ViRml, width: i32, height: i32, hresult: *mut i32) -> i32;
  pub fn vi_rml_load_font(ui: *mut ViRml, path: *const c_char, path_length: usize, fallback: i32) -> i32;
  pub fn vi_rml_confine(ui: *mut ViRml, roots: *const c_char, roots_length: usize) -> i32;
  pub fn vi_rml_load_document(ui: *mut ViRml, path: *const c_char, path_length: usize, document: *mut u32) -> i32;
  pub fn vi_rml_load_document_text(
    ui: *mut ViRml,
    rml: *const c_char,
    rml_length: usize,
    url: *const c_char,
    url_length: usize,
    document: *mut u32,
  ) -> i32;
  pub fn vi_rml_close_document(ui: *mut ViRml, document: u32) -> i32;
  pub fn vi_rml_show_document(ui: *mut ViRml, document: u32, visible: i32) -> i32;
  pub fn vi_rml_set_inner_rml(
    ui: *mut ViRml,
    document: u32,
    id: *const c_char,
    id_length: usize,
    rml: *const c_char,
    rml_length: usize,
  ) -> i32;
  pub fn vi_rml_set_class(
    ui: *mut ViRml,
    document: u32,
    id: *const c_char,
    id_length: usize,
    name: *const c_char,
    name_length: usize,
    on: i32,
  ) -> i32;
  pub fn vi_rml_set_property(
    ui: *mut ViRml,
    document: u32,
    id: *const c_char,
    id_length: usize,
    name: *const c_char,
    name_length: usize,
    value: *const c_char,
    value_length: usize,
  ) -> i32;
  pub fn vi_rml_render(ui: *mut ViRml, next_update: *mut f64, hresult: *mut i32) -> i32;
  pub fn vi_rml_read_pixels(ui: *mut ViRml, pixels: *mut u8, length: usize, hresult: *mut i32) -> i32;
}
