use std::sync::atomic::Ordering;

use vi_scripthook::{
  context::{Program, Script},
  host::NotLoaded,
};

mod support;
use support::{
  game::{self, Call, Game, HANDLE, HELD, LIBRARY_AT, SLOT, STORE, STORE_VTABLE},
  library_and_script, with_globals,
};

fn inside(program: usize) -> Script {
  Script {
    thread: 7,
    program: Program::at(program),
    loads: true,
  }
}

#[test]
fn the_program_is_placed_given_a_slot_written_into_it_and_then_held() {
  let game = Game::new();
  let (mut library, mut script) = library_and_script();
  let _pool = with_globals(&mut library, &mut script);
  LIBRARY_AT.store(library.at(), Ordering::Relaxed);
  let mut host = game.host();

  assert_eq!(host.load(inside(script.at())), Ok(game::own_number()));
  let program = HELD.load(Ordering::Relaxed);
  assert_eq!(
    game::calls(),
    [
      Call::Finish { program },
      Call::AddSlot {
        number: game::own_number()
      },
      Call::Slot { handle: HANDLE },
      Call::AddReference { program },
    ]
  );
  assert_eq!(SLOT.load(Ordering::Relaxed), program as u64);

  // The game has it now: it is not put there twice.
  assert_eq!(host.load(inside(script.at())), Ok(game::own_number()));
  assert_eq!(game::calls(), []);
}

#[test]
fn nothing_of_the_game_is_touched_where_the_program_cannot_be_put_in() {
  let game = Game::new();
  let (mut library, mut script) = library_and_script();
  let _pool = with_globals(&mut library, &mut script);
  let mut host = game.host();

  // The game does not have the library the script names.
  LIBRARY_AT.store(0, Ordering::Relaxed);
  assert_eq!(host.load(inside(script.at())), Err(NotLoaded::LibraryNotLoaded));
  LIBRARY_AT.store(script.at(), Ordering::Relaxed);
  assert_eq!(host.load(inside(script.at())), Err(NotLoaded::LibraryNotLoaded));
  LIBRARY_AT.store(library.at(), Ordering::Relaxed);

  // A script that takes from no library tells nothing of one.
  assert_eq!(host.load(inside(library.at())), Err(NotLoaded::NoLibraryAround));

  // A store that is not this build's, and one with no slot or no entry left.
  STORE[0].store(0x1234, Ordering::Relaxed);
  assert_eq!(
    host.load(inside(script.at())),
    Err(NotLoaded::NotTheStore { vtable: Some(0x1234) })
  );
  STORE[0].store(&raw const STORE_VTABLE as u64, Ordering::Relaxed);
  STORE[0x58 / 8].store(0xFFFF_FFFE, Ordering::Relaxed);
  assert_eq!(host.load(inside(script.at())), Err(NotLoaded::StoreFull));
  STORE[0x58 / 8].store(3, Ordering::Relaxed);
  STORE[0x98 / 8].store(u64::from(u32::MAX) << 32, Ordering::Relaxed);
  assert_eq!(host.load(inside(script.at())), Err(NotLoaded::StoreFull));

  assert_eq!(game::calls(), []);
  assert_eq!(SLOT.load(Ordering::Relaxed), 0);
}
