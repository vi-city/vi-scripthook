use crate::pe::PeHeaders;

/// A build of the game the scripthook was checked against. What it needs of a build it finds by the build's code
/// (`places`), so this only names the build: the layouts the scripthook reads are those of the builds listed here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KnownBuild {
  pub version: &'static str,
  pub time_date_stamp: u32,
  pub size_of_image: u32,
}

pub const KNOWN_BUILDS: &[KnownBuild] = &[KnownBuild {
  version: "1.0.2.1",
  time_date_stamp: 0x6AF7_83D4,
  size_of_image: 0x0B06_D000,
}];

pub fn identify(headers: &PeHeaders) -> Option<&'static KnownBuild> {
  KNOWN_BUILDS
    .iter()
    .find(|build| build.time_date_stamp == headers.time_date_stamp && build.size_of_image == headers.size_of_image)
}

pub fn is_game_pdb(path: &str) -> bool {
  const GAME_PDB: &str = "game_scarlett_master.pdb";
  path
    .rsplit(['/', '\\'])
    .next()
    .is_some_and(|file| file.eq_ignore_ascii_case(GAME_PDB))
}
