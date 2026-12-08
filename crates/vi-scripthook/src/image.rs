//! larp patches the game into `cache\images\larp-image-<hash>.dll` and loads that through the Windows loader. The
//! file name says nothing of the build, so the image is recognised by its headers.
//!
//! `unsafe`: the image's bytes are read in place, as memory no Rust code owns.

#![allow(unsafe_code)]

use vi_core::{
  builds::{self, KnownBuild},
  pe::{ImageView, PeHeaders, SECTION_WRITE},
};
use vi_process::memory::{self, PAGE, Region};

pub struct GameImage {
  pub base: usize,
  pub view: ImageView<'static>,
  pub build: Option<&'static KnownBuild>,
}

const SMALLEST_GAME_IMAGE: u32 = 64 << 20;

pub fn find() -> Option<GameImage> {
  let space = memory::address_space();
  let mut address = space.start;
  while address < space.end {
    let region = Region::at(address)?;
    if region.base() == region.allocation_base()
      && region.is_image()
      && let Some(image) = inspect(region.base())
    {
      return Some(image);
    }
    address = region.end().max(address + PAGE);
  }
  None
}

fn inspect(base: usize) -> Option<GameImage> {
  // A module whose headers do not parse is not the game, whatever the reason.
  let headers = PeHeaders::parse(read(base, PAGE)?).ok()?;
  let build = builds::identify(&headers);
  if build.is_none() && headers.size_of_image < SMALLEST_GAME_IMAGE {
    return None;
  }
  let view = view(base, headers);
  let is_game = build.is_some() || view.pdb_info().is_some_and(|pdb| builds::is_game_pdb(pdb.path));
  is_game.then_some(GameImage { base, view, build })
}

fn view(base: usize, headers: PeHeaders) -> ImageView<'static> {
  let mut ranges = Vec::with_capacity(headers.sections.len() + 1);
  ranges.extend(read(base, PAGE).map(|bytes| (0, bytes)));
  for section in &headers.sections {
    if section.characteristics & SECTION_WRITE == 0 && section.virtual_size != 0 {
      let bytes = read(base + section.rva as usize, section.virtual_size as usize);
      ranges.extend(bytes.map(|bytes| (section.rva, bytes)));
    }
  }
  ImageView::from_ranges(headers, ranges)
}

fn read(address: usize, len: usize) -> Option<&'static [u8]> {
  // SAFETY: callers pass only the headers and read-only sections of an image the Windows loader mapped. The
  // scripthook treats that image as loaded for the rest of the process, which is how larp uses the title: it is
  // never unloaded while the process runs.
  unsafe { memory::bytes(address, len) }
}
