use std::time::{Duration, Instant};

use parking_lot::Mutex;
use vi_scripthook::tasks::{self, Event, SPAN, Seen, Watch};

const STATUS: usize = 0x12;
const WAITING: u8 = 1;
const RAN_TO_COMPLETION: u8 = 5;

/// The tasks commands return are noted in one place for the whole process: one test at a time looks there.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// Bytes that stand in for a task of the game: a descriptor's address first, then a status.
fn task(status: u8) -> Box<[u8; SPAN]> {
  let mut bytes = Box::new([0; SPAN]);
  bytes[..8].copy_from_slice(&0x1234_5678_usize.to_le_bytes());
  bytes[STATUS] = status;
  bytes
}

fn address(task: &[u8; SPAN]) -> usize {
  task.as_ptr() as usize
}

fn events(seen: &[Seen]) -> Vec<Event> {
  seen.iter().map(|seen| seen.event).collect()
}

#[test]
fn a_task_is_seen_when_made_when_it_changes_and_when_it_finishes() {
  let _one = ONE_AT_A_TIME.lock();
  let mut task = task(WAITING);
  let mut watch = Watch::new(0);
  let start = Instant::now();

  tasks::made("CREATE_PED_ASYNC", address(&task));
  let seen = watch.look(start);
  assert_eq!(events(&seen), [Event::Made]);
  assert_eq!(
    (seen[0].command, seen[0].task, seen[0].status(), seen[0].descriptor()),
    ("CREATE_PED_ASYNC", address(&task), Some(WAITING), Some(0x1234_5678))
  );
  // Nothing new is nothing to tell.
  assert_eq!(watch.look(start + Duration::from_secs(1)), []);

  task[0x28] = 7;
  assert_eq!(events(&watch.look(start + Duration::from_secs(2))), [Event::Changed]);

  task[STATUS] = RAN_TO_COMPLETION;
  let seen = watch.look(start + Duration::from_secs(3));
  assert_eq!(events(&seen), [Event::Finished]);
  assert_eq!(seen[0].bytes.map(|bytes| bytes[0x28]), Some(7));

  // The game no longer holds a finished task: its bytes staying as they were is what is waited for.
  assert_eq!(watch.look(start + Duration::from_secs(7)), []);
  assert_eq!(
    events(&watch.look(start + Duration::from_secs(9))),
    [Event::LeftAsItFinished]
  );
  assert_eq!(watch.look(start + Duration::from_secs(60)), []);
}

#[test]
fn a_finished_task_whose_bytes_change_is_told_and_let_go() {
  let _one = ONE_AT_A_TIME.lock();
  let mut task = task(RAN_TO_COMPLETION);
  let mut watch = Watch::new(0);
  let start = Instant::now();

  tasks::made("CREATE_COMPLETED_TRUE_TASK_WITH_RESERVED_ARGS", address(&task));
  let seen = watch.look(start);
  assert_eq!(
    (events(&seen), seen[0].status()),
    (vec![Event::Made], Some(RAN_TO_COMPLETION))
  );

  task[0] = 0xFF;
  assert_eq!(
    events(&watch.look(start + Duration::from_secs(1))),
    [Event::ChangedAfterFinishing]
  );
  assert_eq!(watch.look(start + Duration::from_secs(10)), []);
}

#[test]
fn a_task_that_never_finishes_or_cannot_be_read_is_let_go() {
  let _one = ONE_AT_A_TIME.lock();
  let task = task(WAITING);
  let mut watch = Watch::new(0);
  let start = Instant::now();

  tasks::made("WAIT_FOR_CLOCK_DELAY_ASYNC", address(&task));
  // Nothing is mapped this low: what a command returned was no task.
  tasks::made("CREATE_PED_ASYNC", 0x10);
  let seen = watch.look(start);
  assert_eq!(events(&seen), [Event::Made, Event::Gone]);
  assert_eq!((seen[1].bytes, seen[1].status()), (None, None));

  assert_eq!(watch.look(start + Duration::from_secs(59)), []);
  assert_eq!(
    events(&watch.look(start + Duration::from_secs(61))),
    [Event::StillPending]
  );
  assert_eq!(watch.look(start + Duration::from_secs(200)), []);
}
