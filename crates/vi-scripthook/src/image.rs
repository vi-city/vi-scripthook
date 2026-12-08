//! Finds the game's image among the modules loaded in this process.
//!
//! larp patches the game executable into `cache\images\larp-image-<hash>.dll`
//! and loads that through the Windows loader, at whatever base Windows picks.
//! The file name says nothing about the build, so the image is recognised by
//! its headers: a known build's stamp and size, or the game's PDB name.

use std::slice;

use vi_core::builds::{self, KnownBuild};
use vi_core::pe::{ImageView, PeHeaders};

use crate::memory::{self, PAGE, Region};

pub struct GameImage {
    pub base: usize,
    /// The image's read-only sections, addressed by RVA.
    pub view: ImageView<'static>,
    /// `None` for a build the scripthook has not been checked against.
    pub build: Option<&'static KnownBuild>,
}

/// Images smaller than this are not looked at any closer when their headers
/// match no known build: the game is well over 100 MB.
const SMALLEST_GAME_IMAGE: u32 = 64 << 20;

const SECTION_WRITE: u32 = 0x8000_0000;

/// The game's image, if it is loaded.
pub fn find() -> Option<GameImage> {
    let space = memory::address_space();
    let mut address = space.start;
    while address < space.end {
        let region = Region::at(address)?;
        if region.base == region.allocation_base
            && region.is_image()
            && let Some(image) = inspect(region.base)
        {
            return Some(image);
        }
        address = region.end().max(address + PAGE);
    }
    None
}

fn inspect(base: usize) -> Option<GameImage> {
    let headers = PeHeaders::parse(read(base, PAGE)?).ok()?;
    let build = builds::identify(&headers);
    if build.is_none() && headers.size_of_image < SMALLEST_GAME_IMAGE {
        return None;
    }
    let view = view(base, headers);
    let is_game = build.is_some()
        || view
            .pdb_info()
            .is_some_and(|pdb| builds::is_game_pdb(pdb.path));
    is_game.then_some(GameImage { base, view, build })
}

/// The headers and every section that is mapped, readable and not writable.
/// Writable sections are left out: the game changes them under any reader.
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

/// `len` bytes of a loaded image at `address`, if they can be read.
fn read(address: usize, len: usize) -> Option<&'static [u8]> {
    // SAFETY: the range is committed and readable, and callers pass only the
    // headers and read-only sections of a loaded image. The scripthook treats
    // the game image as loaded for the rest of the process, which is how larp
    // uses it: the title is never unloaded while the process runs.
    memory::is_readable(address, len)
        .then(|| unsafe { slice::from_raw_parts(address as *const u8, len) })
}
