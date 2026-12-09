use std::{
  sync::atomic::{AtomicU64, Ordering},
  time::{Duration, Instant},
};

use parking_lot::MutexGuard;
use vi_natives::{Boxed, PLAIN_TASK};
use vi_scripthook::{
  context::Program,
  managed::{self, Held},
  sources, task_types,
  tasks::{self, Event, Seen, Watch},
};

mod support;
use support::{
  TASK_OF_PED, library_and_script,
  vm::{Call, HANDLE_SLOTS, NEW, SLOTS, calls, given_back, vm},
};

/// What stands in for the game's image: a task in it is one of the game's own.
static IMAGE: [AtomicU64; 8] = [const { AtomicU64::new(0) }; 8];

/// The stand-in VM with nothing held, and no task left over from another test: they share what notes the tasks.
fn alone() -> MutexGuard<'static, ()> {
  let alone = vm();
  let image = IMAGE.as_ptr() as usize;
  // Named by whichever test comes first.
  let _ = tasks::set_image(image..image + size_of_val(&IMAGE));
  drop(Watch::default().look(Instant::now()));
  for slot in &HANDLE_SLOTS {
    slot.store(0, Ordering::Relaxed);
  }
  calls();
  alone
}

/// What the game keeps of a type, as much as is read of a task's: the bytes an object of it has past its header at
/// +0x70, and how many of the last are unused at +0x73.
fn described(size: u16, unused: u8) -> Box<[u64; 17]> {
  let mut described = Box::new([0; 17]);
  described[0x70 / 8] = u64::from(size) | u64::from(unused) << 24;
  described
}

/// A task of that type: the type at +0x00, the status at +0x12, the result at +0x28.
fn task(described: &[u64; 17], status: u8, result: [u64; 2]) -> Box<[u64; 8]> {
  let mut task = Box::new([0; 8]);
  task[0] = described.as_ptr() as u64;
  task[0x10 / 8] = u64::from(status) << 16;
  task[0x28 / 8..0x38 / 8].copy_from_slice(&result);
  task
}

fn at(object: &[u64]) -> usize {
  object.as_ptr() as usize
}

fn seen(command: &'static str, event: Event) -> Seen {
  Seen { command, event }
}

#[test]
fn a_task_is_held_until_all_have_let_go_of_it_and_read_where_its_handle_says() {
  let _alone = alone();
  let described = described(32, 0);
  let mut task = task(&described, 3, [0, 0]);
  let place = at(&*task);

  tasks::made("CLONE_PED_ASYNC", place, None);
  assert_eq!(calls(), [Call::Take { object: place }]);
  let held = tasks::adopt(place as u64).expect("the task the command returned");
  assert!(tasks::adopt(place as u64).is_none(), "it is asked for once");
  assert_eq!(held.status(), Some(3));

  let (mut watch, start) = (Watch::default(), Instant::now());
  assert_eq!(watch.look(start), []);
  task[0x10 / 8] = 5 << 16;
  task[0x28 / 8] = 0x1111;
  assert_eq!(
    watch.look(start + Duration::from_secs(1)),
    [seen("CLONE_PED_ASYNC", Event::Ended(5))]
  );
  assert_eq!(watch.look(start + Duration::from_secs(2)), []);

  // What waits for it still reads it, and where the collector has moved it to.
  let mut cells = [0; 2];
  assert!(held.result(&mut cells));
  assert_eq!(cells, [0x1111, 0]);
  let mut moved = task.clone();
  moved[0x30 / 8] = 0x2222;
  HANDLE_SLOTS[0].store(at(&*moved) as u64 | 1 << 56, Ordering::Relaxed);
  task.fill(0);
  assert!(held.result(&mut cells));
  assert_eq!((held.status(), cells), (Some(5), [0x1111, 0x2222]));

  assert_eq!(calls(), []);
  drop(held);
  assert_eq!(calls(), given_back(0, 0));
}

#[test]
fn a_result_is_no_wider_than_the_task_s_type_has_room_for() {
  let _alone = alone();
  // A task of a bool has 24 bytes of which 7 are unused: one byte of result past the two cells of every task.
  let of_bool = described(24, 7);
  let found = task(&of_bool, 5, [0xFFFF_FFFF_FFFF_FF01, 0xAAAA]);
  // The VM's own task has those two cells and no more.
  let plain = described(16, 0);
  let waited = task(&plain, 5, [0xBBBB, 0xCCCC]);

  let mut cells = [7; 2];
  tasks::made("TEXT_BLOCK_REQUEST_ASYNC", at(&*found), None);
  let held = tasks::adopt(at(&*found) as u64).expect("the task the command returned");
  assert!(held.result(&mut cells));
  assert_eq!(cells, [0x01, 0]);

  tasks::made("WAIT_FOR_CLOCK_DELAY_ASYNC", at(&*waited), None);
  // Only the task of the last command is there to ask for.
  assert!(tasks::adopt(at(&*found) as u64).is_none());
  tasks::made("WAIT_FOR_CLOCK_DELAY_ASYNC", at(&*waited), None);
  let held = tasks::adopt(at(&*waited) as u64).expect("the task the command returned");
  assert!(held.result(&mut cells));
  assert_eq!(cells, [0, 0]);
}

#[test]
fn a_task_of_the_game_s_own_is_kept_as_it_was_returned_and_not_held() {
  let _alone = alone();
  let of_long = described(24, 0);
  let own = task(&of_long, 5, [1, 0x9999]);
  for (cell, value) in IMAGE.iter().zip(own.iter()) {
    cell.store(*value, Ordering::Relaxed);
  }
  let place = IMAGE.as_ptr() as usize;
  NEW.store(0x6666_0000, Ordering::Relaxed);
  let source = sources::make().expect("a source is made");
  calls();

  tasks::made("WAIT_FOR_KEYED_RESOURCE_ASYNC", place, Some(source));
  // No handle is taken of it, and the source of a token it never saw goes at once.
  assert!(calls().contains(&Call::Dispose(0x6666_0000)));
  let held = tasks::adopt(place as u64).expect("the task the command returned");

  // The game hands the same task to the next command, with another result.
  IMAGE[0x28 / 8].store(0, Ordering::Relaxed);
  IMAGE[0x10 / 8].store(0, Ordering::Relaxed);
  let mut cells = [7; 2];
  assert!(held.result(&mut cells));
  assert_eq!((held.status(), cells), (Some(5), [1, 0]));
  assert_eq!(
    Watch::default().look(Instant::now()),
    [seen("WAIT_FOR_KEYED_RESOURCE_ASYNC", Event::Ended(5))]
  );
}

#[test]
fn a_result_that_is_a_reference_gives_the_struct_it_refers_to_or_null() {
  let _alone = alone();
  // The object the result refers to has its type first and the struct after it: twenty bytes of one here.
  let of_struct = described(20, 0);
  let object = [at(&*of_struct) as u64, 0x1111, 0x2222, 0xFFFF_FFFF_0000_3333];
  let of_wrapper = described(24, 0);
  let mut task = task(&of_wrapper, 5, [at(&object) as u64, 0]);

  tasks::made("GET_VEHICLE_RATINGS_ASYNC", at(&*task), None);
  let held = tasks::adopt(at(&*task) as u64).expect("the task the command returned");
  assert_eq!(held.boxed(), Some(Boxed::Cells(vec![0x1111, 0x2222, 0x3333])));

  task[0x28 / 8] = 0;
  assert_eq!(held.boxed(), Some(Boxed::Null));
  // What is no object is nothing to read a struct from.
  task[0x28 / 8] = 0x10;
  assert_eq!(held.boxed(), None);
}

#[test]
fn a_task_that_does_not_end_is_told_of_once_and_held_on_with_its_source() {
  let _alone = alone();
  let plain = described(16, 0);
  let mut task = task(&plain, 3, [0, 0]);
  NEW.store(0x6666_0000, Ordering::Relaxed);
  let source = sources::make().expect("a source is made");

  tasks::made("WAIT_FOR_CLOCK_DELAY_ASYNC", at(&*task), Some(source));
  let (mut watch, start) = (Watch::default(), Instant::now());
  assert_eq!(watch.look(start), []);
  // Nobody asked for it: the watch alone holds it, and its source with it.
  assert!(tasks::adopt(at(&*task) as u64).is_none());
  assert_eq!(watch.look(start + Duration::from_secs(59)), []);
  assert_eq!(
    watch.look(start + Duration::from_secs(61)),
    [seen("WAIT_FOR_CLOCK_DELAY_ASYNC", Event::StillPending)]
  );
  assert_eq!(watch.look(start + Duration::from_secs(200)), []);
  assert!(!calls().contains(&Call::Dispose(0x6666_0000)));

  task[0x10 / 8] = 6 << 16;
  assert_eq!(
    watch.look(start + Duration::from_secs(300)),
    [seen("WAIT_FOR_CLOCK_DELAY_ASYNC", Event::Ended(6))]
  );
  // Ended, it is let go of, and the source of its token is disposed of.
  let let_go = calls();
  assert!(let_go.contains(&Call::Dispose(0x6666_0000)));
  assert_eq!(
    let_go
      .iter()
      .filter(|call| matches!(call, Call::Release { .. }))
      .count(),
    2
  );
}

#[test]
fn a_task_the_vm_has_no_handle_for_cannot_be_read() {
  let _alone = alone();
  let plain = described(16, 0);
  let task = task(&plain, 3, [0, 0]);
  let taken: Vec<Held> = (1..=SLOTS)
    .map(|object| Held::new(object << 12).expect("a handle is free"))
    .collect();

  tasks::made("WAIT_FOR_CLOCK_DELAY_ASYNC", at(&*task), None);
  let held = tasks::adopt(at(&*task) as u64).expect("the task the command returned");
  assert_eq!(held.status(), None);
  assert!(!held.result(&mut [0; 1]));
  assert_eq!(
    Watch::default().look(Instant::now()),
    [seen("WAIT_FOR_CLOCK_DELAY_ASYNC", Event::Gone)]
  );
  drop(taken);
}

#[test]
fn an_index_is_worked_out_and_checked_in_the_program_the_commands_are_called_in() {
  let _alone = alone();
  let (mut library, script) = library_and_script();
  let task = managed::own_type(46).expect("the stand-in VM is named");
  // The library's tasks of a ped and of a long, the second with a result that is a reference.
  library.describe(2, 0x3025, task);
  library.describe(3, 0x7025, task);
  let of = |index: i32| task_types::of(index).map(|named| named.result_is_reference);

  // The scripthook has no thread yet: only the VM's own task is known.
  task_types::called_in(None);
  assert_eq!((task_types::index(TASK_OF_PED), of(4)), (None, None));
  assert_eq!(of(PLAIN_TASK), Some(false));

  task_types::called_in(Some(Program::at(script.at())));
  assert_eq!(task_types::index(TASK_OF_PED), Some(4));
  assert_eq!(task_types::index(0x9999), None);
  assert_eq!((of(4), of(5)), (Some(false), Some(true)));
  // A type that is no task's, an index past the types, and the VM's own types other than its task.
  assert_eq!((of(2), of(99), of(PLAIN_TASK + 1), of(-1)), (None, None, None, None));
  task_types::called_in(None);
}
