//! Telling the game's image from the others in a process.

use vi_core::builds::is_game_pdb;

#[test]
fn recognises_the_game_pdb_by_file_name() {
  assert!(is_game_pdb("X:/src/game/Build/master/game_scarlett_master.pdb"));
  assert!(is_game_pdb(r"X:\src\Game_Scarlett_Master.pdb"));
  assert!(is_game_pdb("game_scarlett_master.pdb"));
  assert!(!is_game_pdb("X:/src/game_scarlett_master.pdb/other.pdb"));
  assert!(!is_game_pdb("X:/src/not_game_scarlett_master.pdb"));
  assert!(!is_game_pdb(""));
}
