mod support;

use support::{file, native, prototypes};
use vi_natives_gen::{
  GenerateError, GeneratedFile, Inputs,
  prototypes::InputError,
  tasks::{self, Task},
};

const WAIT: &str = "0x0000000000000003";
const CLONE: &str = "0x0000000000000004";

fn waits() -> String {
  native(
    Some("WAIT_ASYNC"),
    &[
      "cancellationToken: managedCancellationToken?",
      "taskTypeIndex: typeIndex",
    ],
    "managedTask",
  )
}

fn clones() -> String {
  native(
    Some("CLONE_PED_ASYNC"),
    &[
      "ped: ped",
      "cancellationToken: managedCancellationToken",
      "taskTypeIndex: typeIndex",
    ],
    "managedTask",
  )
}

fn generate(natives: &[(&str, String)], tasks: &str) -> Result<Vec<GeneratedFile>, GenerateError> {
  vi_natives_gen::generate(&Inputs {
    tasks: Some(tasks),
    ..Inputs::new(&prototypes(natives))
  })
}

fn entry(entry: &str, problem: &'static str) -> InputError {
  InputError::Entry {
    entry: entry.to_owned(),
    problem,
  }
}

#[test]
fn a_command_s_task_is_of_what_the_table_says() {
  let table = format!(
    "# hash, command, kind, task type, type hash, and the evidence\n\
     {WAIT}\tWAIT_ASYNC\tnone\tTask\t-\t0\n\
     {CLONE}\tCLONE_PED_ASYNC\tped\tTask`1<Ped>\t0x50C400F33D4A0D55\t16\t6 call sites\n"
  );
  let hours = native(Some("GET_CLOCK_HOURS"), &[], "int32");
  let files = generate(
    &[(WAIT, waits()), (CLONE, clones()), ("0x0000000000000005", hours)],
    &table,
  )
  .expect("the prototypes and the table are valid");
  let index = file(&files, "mod.rs");

  assert!(index.contains(r#"name: "WAIT_ASYNC""#));
  assert!(index.contains(r#"ret: Some(V::Opaque { name: "managedTask", cells: 1 }), task: Some(K::Nothing) }"#));
  assert!(index.contains(r#"task: Some(K::Ped) }"#));
  assert!(index.contains("ret: Some(V::Int { bits: 32, signed: true }), task: None }"));
  // The VM's own task is no type of a program: it has no hash.
  assert!(index.contains("pub static TASK_TYPES: &[(K, u64)] = &[\n  (K::Ped, 0x50C400F33D4A0D55),\n];\n"));
}

#[test]
fn without_the_table_no_command_s_task_is_told() {
  let files =
    vi_natives_gen::generate(&Inputs::new(&prototypes(&[(WAIT, waits())]))).expect("the prototypes are valid");
  let index = file(&files, "mod.rs");
  assert!(index.contains("task: None }"));
  assert!(index.contains("pub static TASK_TYPES: &[(K, u64)] = &[\n];\n"));
}

#[test]
fn every_command_that_returns_a_task_is_in_the_table_and_no_other() {
  let of_ped = format!("{CLONE}\tCLONE_PED_ASYNC\tped\tTask`1<Ped>\t0x50C400F33D4A0D55\n");
  assert_eq!(
    generate(&[(WAIT, waits()), (CLONE, clones())], &of_ped).err(),
    Some(GenerateError::NoTask {
      command: "WAIT_ASYNC".to_owned()
    })
  );

  // A command that takes no index for its task, or not last, is not one the table is of.
  let hours = native(Some("GET_CLOCK_HOURS"), &[], "int32");
  let unordered = native(
    Some("CLONE_PED_ASYNC"),
    &[
      "taskTypeIndex: typeIndex",
      "cancellationToken: managedCancellationToken",
    ],
    "managedTask",
  );
  for (not_async, command) in [(hours, "GET_CLOCK_HOURS"), (unordered, "CLONE_PED_ASYNC")] {
    assert_eq!(
      generate(&[(CLONE, not_async)], &of_ped).err(),
      Some(GenerateError::NotAsync {
        command: command.to_owned()
      })
    );
  }

  assert_eq!(
    generate(
      &[(WAIT, waits())],
      &format!("{WAIT}\tWAIT_ASYNC\tnone\tTask\t-\n{of_ped}")
    )
    .err(),
    Some(GenerateError::NoPrototype {
      hash: 4,
      name: "CLONE_PED_ASYNC".to_owned()
    })
  );
}

#[test]
fn a_row_of_the_table_names_a_known_kind_with_one_type() {
  let row = |kind: &str, hash: &str| format!("{CLONE}\tCLONE_PED_ASYNC\t{kind}\tTask`1<Ped>\t{hash}\n");
  let parsed = tasks::parse(&row("ped", "0x50C400F33D4A0D55")).expect("the row is valid");
  assert_eq!(
    (parsed[0].hash, parsed[0].task.variant(), parsed[0].task.type_hash),
    (4, "Ped", Some(0x50C4_00F3_3D4A_0D55))
  );
  let plain = tasks::parse(&format!("{WAIT}\tWAIT_ASYNC\tnone\tTask\t-\n")).expect("the row is valid");
  assert_eq!(
    plain[0].task,
    Task {
      kind: 0,
      type_hash: None
    }
  );

  let problem = |table: &str| tasks::parse(table).err();
  assert_eq!(
    problem(&row("pet", "0x1")),
    Some(entry(CLONE, "is of a kind of task the generator does not know"))
  );
  assert_eq!(
    problem(&row("ped", "1303")),
    Some(entry(CLONE, "has a type hash that is not a 0x hash, nor `-`"))
  );
  assert_eq!(
    problem(&format!("{}{}", row("ped", "0x1"), row("ped", "0x1"))),
    Some(entry(CLONE, "is there twice"))
  );
  let other = format!("{WAIT}\tWAIT_ASYNC\tped\tTask`1<Ped>\t0x2\n");
  assert_eq!(
    problem(&format!("{}{other}", row("ped", "0x1"))),
    Some(entry(WAIT, "gives its kind of task another type than a row before it"))
  );
  assert_eq!(problem(&format!("{CLONE}\n")), Some(entry(CLONE, "has no command")));
}
