use std::sync::atomic::Ordering;

use vi_scripthook::context::{Program, Script};

mod support;
use support::{
  game::{self, Call, Game, LIBRARY_AT, NEXT, STATE_AND_NUMBER, THREAD},
  library_and_script, with_globals,
};

/// A script of the game's pool, whose program takes from the library: where the scripthook's thread is started.
fn of_the_pool(program: usize) -> Script {
  Script {
    thread: 7,
    program: Program::at(program),
    loads: true,
  }
}

fn start() -> Call {
  Call::Start {
    program: u64::from(game::own_number()),
    arguments: 0,
    entry: 0,
  }
}

#[test]
fn the_program_is_put_into_the_game_and_a_thread_started_on_it_once() {
  let game = Game::new();
  let (mut library, mut script) = library_and_script();
  let _pool = with_globals(&mut library, &mut script);
  LIBRARY_AT.store(library.at(), Ordering::Relaxed);
  let mut own = game.own();

  own.keep(of_the_pool(script.at()));
  let made = game::calls();
  assert!(matches!(
    made[..4],
    [
      Call::Finish { .. },
      Call::AddSlot { .. },
      Call::Slot { .. },
      Call::AddReference { .. }
    ]
  ));
  assert_eq!(made[4..], [start()], "with nothing passed, on the entry of the key 0");

  // A thread that lives is left as it is.
  own.keep(of_the_pool(script.at()));
  assert_eq!(game::calls(), []);
}

#[test]
fn a_thread_the_game_ended_is_started_again_on_the_program_already_there() {
  let game = Game::new();
  let (mut library, mut script) = library_and_script();
  let _pool = with_globals(&mut library, &mut script);
  LIBRARY_AT.store(library.at(), Ordering::Relaxed);
  let mut own = game.own();
  own.keep(of_the_pool(script.at()));
  game::calls();

  // Ended, as every thread is when a save is loaded: the state says so before the pool takes the thread back.
  THREAD[STATE_AND_NUMBER].store(7 << 32, Ordering::Relaxed);
  own.keep(of_the_pool(script.at()));
  assert_eq!(game::calls(), [start()]);

  // Taken back by the pool and given to another script, under another number.
  THREAD[0x348 / 8].store(77, Ordering::Relaxed);
  own.keep(of_the_pool(script.at()));
  assert_eq!(game::calls(), [start()]);
}

#[test]
fn a_start_the_game_refuses_leaves_no_thread_and_is_tried_at_the_next_look() {
  let game = Game::new();
  let (mut library, mut script) = library_and_script();
  let _pool = with_globals(&mut library, &mut script);
  LIBRARY_AT.store(library.at(), Ordering::Relaxed);
  let mut own = game.own();

  NEXT.store(0, Ordering::Relaxed);
  own.keep(of_the_pool(script.at()));
  assert_eq!(game::calls().last(), Some(&start()));
  own.keep(of_the_pool(script.at()));
  assert_eq!(game::calls(), [start()]);

  NEXT.store(9, Ordering::Relaxed);
  own.keep(of_the_pool(script.at()));
  own.keep(of_the_pool(script.at()));
  assert_eq!(game::calls(), [start()], "started, and then left alone");
}

#[test]
fn no_thread_is_started_where_the_program_cannot_be_put_into_the_game() {
  let game = Game::new();
  let (library, _script) = library_and_script();
  LIBRARY_AT.store(library.at(), Ordering::Relaxed);
  let mut own = game.own();

  // A script whose program tells nothing of the library.
  own.keep(of_the_pool(library.at()));
  assert_eq!(game::calls(), []);
}
