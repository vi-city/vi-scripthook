use vi_core::program::Library;
use vi_scripthook::context::{NoScript, Program, Script, Thread};

mod support;
use support::{Built, TASK_OF_LONG, TASK_OF_PED, library_and_script, with_globals};

#[test]
fn a_type_is_named_by_where_it_is_among_the_types_of_the_program_and_those_it_takes_from() {
  let (library, script) = library_and_script();
  let (library, script) = (Program::at(library.at()), Program::at(script.at()));

  assert_eq!((library.number(), library.type_count()), (Some(0x4839_1B87), Some(5)));
  assert_eq!(script.imports(), [(script, 0), (library, 2)]);

  // Sorted by hash, the library's types are 0x1111, 0x2222, the ped's task, the long's, and the last.
  assert_eq!(library.type_index(TASK_OF_PED), Some(2));
  assert_eq!(library.type_index(TASK_OF_LONG), Some(3));
  // The script names the library's types after its own two.
  assert_eq!(script.type_index(TASK_OF_PED), Some(4));
  assert_eq!(script.type_index(TASK_OF_LONG), Some(5));
  assert_eq!(script.type_index(0x4444), Some(1));
  assert_eq!(script.type_index(0x5555), None);
}

#[test]
fn a_type_is_found_by_its_index_and_told_to_be_a_task_s_or_not() {
  /// Where the VM's own `Task` is described, for this test.
  const TASK: usize = 0x7000_0000;
  let (mut library, script) = library_and_script();
  // A task of a ped: two cells of every task are references, and its result is not. 5 in the low bits, and a bit
  // a cell from the twelfth on.
  library.describe(2, 0x3025, TASK);
  // A task whose result is a reference too.
  library.describe(3, 0x7025, TASK);
  // A type that extends another.
  library.describe(0, 0x3025, 0x1234_0000);
  let script = Program::at(script.at());

  // The script names the library's five types after its own two.
  assert_eq!(script.task_type(4, TASK), Some(false));
  assert_eq!(script.task_type(5, TASK), Some(true));
  assert_eq!(script.task_type(2, TASK), None);
  assert_eq!(script.task_type(0, TASK), None);
  assert_eq!((script.type_at(6).is_some(), script.type_at(7)), (true, None));
  assert_eq!(script.task_type(7, TASK), None);
  assert_eq!(Program::at(0x10).type_at(0), None);
}

#[test]
fn a_program_that_takes_types_from_nothing_cannot_name_the_tasks() {
  let mut alone = Built::new(0xB407_AF85, vec![0x7777, 0x8888]);
  alone.import(&[(alone.at(), 0)]);
  let alone = Program::at(alone.at());

  assert_eq!(alone.type_index(0x8888), Some(1));
  assert_eq!(alone.type_index(TASK_OF_LONG), None);
  assert_eq!(alone.type_index(TASK_OF_PED), None);
}

#[test]
fn the_script_of_a_context_is_its_threads_and_what_is_not_there_is_no_script() {
  let (_library, script) = library_and_script();
  // A thread of the game: its program at +0x270, its state at +0x344, its number at +0x348, its priority at +0x34C,
  // and what loads assets for it at +0x378.
  let mut thread = vec![0u64; 0x380 / 8];
  thread[0x270 / 8] = script.at() as u64;
  thread[0x340 / 8] = 2 << 32;
  thread[0x348 / 8] = 220 | 7 << 32;
  let context = [0u64, thread.as_ptr() as u64];
  let context = context.as_ptr() as usize;

  let at = Thread::at(thread.as_ptr() as usize);
  assert_eq!((at.number(), at.state(), at.priority()), (Some(220), Some(2), Some(7)));
  assert_eq!(at.program(), Some(Program::at(script.at())));
  let read = Script {
    thread: 220,
    program: Program::at(script.at()),
    loads: false,
  };
  assert_eq!(Script::of(context), Ok(read));

  // What loads assets holds the number of its thread at +0x1C: a thread with one of its own loads.
  let of_another = [0u64, 0, 0, 221 << 32];
  thread[0x378 / 8] = of_another.as_ptr() as u64;
  assert!(!at.loads());
  let of_this = [0u64, 0, 0, 220 << 32];
  thread[0x378 / 8] = of_this.as_ptr() as u64;
  assert_eq!(Script::of(context), Ok(Script { loads: true, ..read }));
  // The game's other threads keep a small number there, which is no address.
  thread[0x378 / 8] = 3;
  assert!(!at.loads());

  // Where the way to the script ends is told, with where the next step was looked for.
  thread[0x270 / 8] = 0;
  assert_eq!(
    Script::of(context),
    Err(NoScript::Program {
      thread: thread.as_ptr() as usize
    })
  );
  let no_thread = [0u64; 2];
  let no_thread = no_thread.as_ptr() as usize;
  assert_eq!(Script::of(no_thread), Err(NoScript::Thread { context: no_thread }));
  assert_eq!(Script::of(0x10), Err(NoScript::Thread { context: 0x10 }));
  // Memory that is no program or no thread gives nothing, and stops nothing.
  assert_eq!(Program::at(0x10).number(), None);
  assert_eq!(Program::at(0x10).type_index(TASK_OF_LONG), None);
  assert_eq!(Program::at(0x10).imports(), []);
  assert_eq!((Thread::at(0x10).number(), Thread::at(0x10).state()), (None, None));
  assert!(!Thread::at(0x10).loads());
}

#[test]
fn what_is_written_down_of_a_library_is_read_from_a_program_that_takes_from_it() {
  let (mut library, mut script) = library_and_script();
  let _pool = with_globals(&mut library, &mut script);

  let read = Program::at(script.at())
    .library(0x4839_1B87)
    .expect("the script takes from it");
  assert_eq!(
    read,
    Library {
      number: 0x4839_1B87,
      layout: 0xAABB_CCDD,
      types: 5,
      globals: 576,
      globals_align: 16,
      references: vec![0b1001, 1 | 1 << 7],
    }
  );

  // Not from a program that does not take from it, the library itself among them, nor from one without the bits.
  assert_eq!(Program::at(script.at()).library(0x42), None);
  assert_eq!(Program::at(library.at()).library(0x4839_1B87), None);
  script.bytes[0x110 / 8] = 0x190;
  assert_eq!(Program::at(script.at()).library(0x4839_1B87), None);
  // Nor from a library, which has no order to set others up in.
  script.bytes[0x110 / 8] = 0x192;
  script.bytes[0x130 / 8] = u64::from(u32::MAX);
  assert_eq!(Program::at(script.at()).library(0x4839_1B87), None);
}
