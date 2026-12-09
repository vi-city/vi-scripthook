use vi_scripthook::context::{NoScript, Program, Script, TASK_OF_LONG, TASK_OF_PED};

const TYPE: usize = 136;

/// A program as the game keeps one, as much of it as is read: its number, its types sorted by the hash of their
/// names, and the rows of the programs it takes types from. The rows are filled in once every program has an
/// address.
struct Built {
  bytes: Vec<u64>,
  _types: Vec<u64>,
  rows: Vec<u64>,
}

impl Built {
  fn new(number: u32, mut hashes: Vec<u64>) -> Self {
    hashes.sort_unstable();
    let mut types = vec![0u64; hashes.len() * TYPE / 8];
    for (index, hash) in hashes.iter().enumerate() {
      types[index * TYPE / 8 + 2] = *hash;
    }
    let mut bytes = vec![0u64; 0x150 / 8];
    bytes[0x10 / 8] = u64::from(number);
    // The count is the upper half of the eight bytes at +0x28.
    bytes[0x28 / 8] = (hashes.len() as u64) << 32;
    bytes[0x30 / 8] = types.as_ptr() as u64;
    Self {
      bytes,
      _types: types,
      rows: Vec::new(),
    }
  }

  fn at(&self) -> usize {
    self.bytes.as_ptr() as usize
  }

  /// `imports` are a program's address and the first index its types have in this one, this program first.
  fn import(&mut self, imports: &[(usize, u32)]) {
    self.rows = imports
      .iter()
      .flat_map(|(program, first)| [*program as u64, 0, u64::from(*first)])
      .collect();
    // The count is the upper half of the eight bytes at +0x140.
    self.bytes[0x140 / 8] = (imports.len() as u64) << 32;
    self.bytes[0x148 / 8] = self.rows.as_ptr() as u64;
  }
}

/// The library every script takes the tasks' types from, and a script that does.
fn library_and_script() -> (Built, Built) {
  let mut library = Built::new(
    0x4839_1B87,
    vec![0x1111, TASK_OF_PED, TASK_OF_LONG, u64::MAX - 5, 0x2222],
  );
  let mut script = Built::new(0x0000_0042, vec![0x3333, 0x4444]);
  library.import(&[(library.at(), 0)]);
  script.import(&[(script.at(), 0), (library.at(), 2)]);
  (library, script)
}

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
fn a_program_that_takes_types_from_nothing_cannot_name_the_tasks() {
  let mut alone = Built::new(0xB407_AF85, vec![0x7777, 0x8888]);
  alone.import(&[(alone.at(), 0)]);
  let alone = Program::at(alone.at());

  assert_eq!(alone.type_index(0x8888), Some(1));
  assert_eq!(alone.type_index(TASK_OF_LONG), None);
  assert_eq!(alone.type_index(TASK_OF_PED), None);
}

#[test]
fn the_script_of_a_thread_is_read_through_its_storage_and_what_is_not_there_is_no_script() {
  let (_library, script) = library_and_script();
  // A thread of the game: its program at +0x270, its number at +0x348, and what loads assets for it at +0x378.
  let mut thread = vec![0u64; 0x380 / 8];
  thread[0x270 / 8] = script.at() as u64;
  thread[0x348 / 8] = 220;
  let context = [0u64, thread.as_ptr() as u64];
  // The thread's storage, with the context at +0x1478.
  let mut block = vec![0u64; 0x1480 / 8];
  block[0x1478 / 8] = context.as_ptr() as u64;

  let storage = block.as_ptr() as usize;
  let read = Script {
    thread: 220,
    program: Program::at(script.at()),
    loads: false,
  };
  assert_eq!(Script::of(storage), Ok(read));

  // What loads assets in the thread's name is at +0x378.
  thread[0x378 / 8] = 0x1000;
  assert_eq!(Script::of(storage), Ok(Script { loads: true, ..read }));

  // Where the way to the script ends is told, with where the next step was looked for.
  thread[0x270 / 8] = 0;
  assert_eq!(
    Script::of(storage),
    Err(NoScript::Program {
      thread: thread.as_ptr() as usize
    })
  );
  let no_thread = [0u64; 2];
  block[0x1478 / 8] = no_thread.as_ptr() as u64;
  assert_eq!(
    Script::of(storage),
    Err(NoScript::Thread {
      context: no_thread.as_ptr() as usize
    })
  );
  // A thread that runs no script has no context.
  block[0x1478 / 8] = 0;
  assert_eq!(Script::of(storage), Err(NoScript::Context { storage }));
  assert_eq!(Script::of(0x10), Err(NoScript::Context { storage: 0x10 }));
  // Memory that is no program gives nothing, and stops nothing.
  assert_eq!(Program::at(0x10).number(), None);
  assert_eq!(Program::at(0x10).type_index(TASK_OF_LONG), None);
  assert_eq!(Program::at(0x10).imports(), []);
}
