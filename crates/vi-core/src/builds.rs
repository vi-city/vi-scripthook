//! Game builds the scripthook has been checked against.

use crate::pe::PeHeaders;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KnownBuild {
    /// The version the native catalog gives this executable.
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
    KNOWN_BUILDS.iter().find(|build| {
        build.time_date_stamp == headers.time_date_stamp
            && build.size_of_image == headers.size_of_image
    })
}

/// Whether a CodeView record's PDB path is the game's. This is how a build
/// missing from [`KNOWN_BUILDS`] is still told apart from the other images in
/// the process.
pub fn is_game_pdb(path: &str) -> bool {
    const GAME_PDB: &str = "game_scarlett_master.pdb";
    path.rsplit(['/', '\\'])
        .next()
        .is_some_and(|file| file.eq_ignore_ascii_case(GAME_PDB))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_the_game_pdb_by_file_name() {
        assert!(is_game_pdb(
            "X:/src/game/Build/master/game_scarlett_master.pdb"
        ));
        assert!(is_game_pdb(r"X:\src\Game_Scarlett_Master.pdb"));
        assert!(is_game_pdb("game_scarlett_master.pdb"));
        assert!(!is_game_pdb("X:/src/game_scarlett_master.pdb/other.pdb"));
        assert!(!is_game_pdb("X:/src/not_game_scarlett_master.pdb"));
        assert!(!is_game_pdb(""));
    }
}
