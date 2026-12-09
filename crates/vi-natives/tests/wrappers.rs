// The stand-in for the game reads and writes through the pointers a wrapper passes, as a handler does.
#![allow(unsafe_code)]

use std::{
  cell::RefCell,
  ffi::{CStr, c_char},
  sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
  },
};

use vi_natives::{
  CancellationSource, CancellationToken, HeldTask, NATIVES, PLAIN_TASK, Source, Subtype, TaskHost, TaskType, Vector3,
  commands,
  signature::{Param, TaskOf, TaskResult, Value},
  types::{Entity, LookupRecordHeader, Ped, Vehicle, WeaponGuid},
};

const FILL_KEYED_LOOKUP_RECORD_HEADER: u64 = 0xCF7B_019C_E3A9_2DC9;
const GET_CLOCK_HOURS: u64 = 0x3D4E_6E66_37D3_0DF7;
const GET_ENTITY_COORDS: u64 = 0x6C66_0BB2_5792_A0F9;
const GET_HASH_KEY: u64 = 0x36D4_0BF6_D8EA_1B16;
const GET_LOCAL_PLAYER_PED: u64 = 0x6471_F11F_F69D_8A77;
const GET_MODEL_DIMENSIONS: u64 = 0x2FAB_5818_2347_222A;
const GET_POSIX_TIME: u64 = 0x587B_1BAA_6FCC_752B;
const REMOVE_WEAPON_FROM_PED_BY_GUID: u64 = 0x6E7E_EB7A_AE3C_48EA;
const SET_ENTITY_HEADING_RADIANS: u64 = 0xBA3B_9AE4_30D4_63F9;

thread_local! {
  static RESULT: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
  static CALLS: RefCell<Vec<(u64, Vec<u64>)>> = const { RefCell::new(Vec::new()) };
}

/// Records the call and answers with the cells the test set; for some commands, does what their handlers do with
/// the pointers they are given.
unsafe fn game(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  CALLS.with_borrow_mut(|calls| calls.push((hash, args.to_vec())));
  RESULT.with_borrow(|result| ret.copy_from_slice(&result[..ret.len()]));
  // SAFETY: the wrappers under test pass pointers to live values of these layouts, which is what is being tested.
  unsafe {
    match hash {
      GET_HASH_KEY if args[0] != 0 => {
        let string = args[0] as *const u8;
        let characters = string.add(0x28);
        let elsewhere = *string.add(0x14) & 0x04 != 0;
        let characters = if elsewhere {
          *characters.cast::<*const c_char>()
        } else {
          characters.cast()
        };
        ret[0] = CStr::from_ptr(characters).to_bytes().len() as u64;
      }
      GET_MODEL_DIMENSIONS => {
        *(args[1] as *mut [f32; 4]) = [1.0, 2.0, 3.0, 99.0];
        *(args[2] as *mut [f32; 4]) = [4.0, 5.0, 6.0, 99.0];
      }
      GET_POSIX_TIME => {
        for (cell, value) in args.iter().zip([2026, 12, 9, 13, 37, 5]) {
          *(*cell as *mut i32) = value;
        }
      }
      // The handler writes the 12 bytes of the record, and no more.
      FILL_KEYED_LOOKUP_RECORD_HEADER => *(args[1] as *mut [u32; 3]) = [0x11, 0x22, 0x33],
      REMOVE_WEAPON_FROM_PED_BY_GUID if args[2] != 0 => ret[0] = (*(args[2] as *const [u64; 2]))[1],
      _ => {}
    }
  }
}

fn answering(cells: &[u64]) {
  // Set by whichever test runs first.
  let _ = vi_natives::set_invoker(game);
  RESULT.set(cells.iter().copied().chain([0; 4]).collect());
  CALLS.set(Vec::new());
}

fn calls() -> Vec<(u64, Vec<u64>)> {
  CALLS.take()
}

#[test]
fn a_wrapper_passes_its_arguments_as_cells_and_reads_the_result() {
  let position = Vector3::new(1.5, -2.0, 30.0);
  answering(&position.to_cells());
  // SAFETY: the invoker is the stand-in above.
  assert_eq!(
    unsafe { commands::get_entity_coords(Entity([0xAAAA, 0xBBBB]), true) },
    position
  );
  assert_eq!(calls(), [(GET_ENTITY_COORDS, vec![0xAAAA, 0xBBBB, 1])]);

  answering(&[14]);
  // SAFETY: as above.
  assert_eq!(unsafe { commands::get_clock_hours() }, 14);
  assert_eq!(calls(), [(GET_CLOCK_HOURS, vec![])]);
}

#[test]
fn a_command_that_takes_an_entity_takes_a_ped_or_a_vehicle_as_it_is() {
  let position = Vector3::new(1.5, -2.0, 30.0);
  answering(&position.to_cells());
  // SAFETY: the invoker is the stand-in above.
  assert_eq!(unsafe { commands::get_entity_coords(Ped([7, 9]), true) }, position);
  // SAFETY: as above.
  unsafe { commands::get_entity_coords(Vehicle([3, 4]), false) };
  assert_eq!(
    calls(),
    [(GET_ENTITY_COORDS, vec![7, 9, 1]), (GET_ENTITY_COORDS, vec![3, 4, 0])]
  );

  // Down the other way is the caller's word, with the same cells.
  let entity = Entity::from(Ped([7, 9]));
  assert_eq!(Ped::assume(entity), Ped([7, 9]));
}

#[test]
fn a_value_that_is_only_carried_keeps_the_cells_a_command_gave() {
  answering(&[0, 0]);
  // SAFETY: the invoker is the stand-in above.
  assert!(unsafe { commands::get_local_player_ped() }.is_null());
  answering(&[7, 9]);
  // SAFETY: as above.
  let ped = unsafe { commands::get_local_player_ped() };
  assert_eq!(ped, Ped([7, 9]));
  assert!(!ped.is_null());
  assert_eq!(Entity::from(ped), Entity([7, 9]));
}

#[test]
#[expect(
  deprecated,
  reason = "an alias says which name to use: what is tested is that it is the same command"
)]
fn an_alias_calls_the_command_it_is_another_name_for() {
  answering(&[7, 9]);
  // SAFETY: the invoker is the stand-in above.
  assert_eq!(unsafe { commands::player_ped_id() }, Ped([7, 9]));
  assert_eq!(calls(), [(GET_LOCAL_PLAYER_PED, vec![])]);

  let position = Vector3::new(1.5, -2.0, 30.0);
  answering(&[]);
  // SAFETY: as above.
  unsafe { commands::set_entity_heading(Entity([1, 2]), position.x) };
  assert_eq!(
    calls(),
    [(SET_ENTITY_HEADING_RADIANS, vec![1, 2, u64::from(1.5f32.to_bits())])]
  );
}

#[test]
fn a_string_reaches_the_handler_the_way_the_game_reads_one() {
  answering(&[]);
  // SAFETY: the invoker is the stand-in above.
  assert_eq!(unsafe { commands::get_hash_key(Some(c"adder")) }, 5);
  // SAFETY: as above.
  unsafe { commands::get_hash_key(None) };
  assert_eq!(calls()[1], (GET_HASH_KEY, vec![0]));
}

#[test]
fn values_a_command_writes_through_references_come_back() {
  answering(&[]);
  let (mut minimum, mut maximum) = (Vector3::default(), Vector3::default());
  // SAFETY: the invoker is the stand-in above.
  unsafe { commands::get_model_dimensions(0x1234, &mut minimum, &mut maximum) };
  // The handler writes four floats through each reference: the fourth is not the vector's.
  assert_eq!(minimum, Vector3::new(1.0, 2.0, 3.0));
  assert_eq!(maximum, Vector3::new(4.0, 5.0, 6.0));
  assert_eq!(calls()[0].1[0], 0x1234);

  let mut time = [0; 6];
  let [year, month, day, hour, minute, second] = &mut time;
  // SAFETY: as above.
  unsafe { commands::get_posix_time(year, month, day, hour, minute, second) };
  assert_eq!(time, [2026, 12, 9, 13, 37, 5]);
}

#[test]
fn a_carried_value_a_command_writes_is_cleared_before_the_call() {
  answering(&[1]);
  let mut record = LookupRecordHeader([u64::MAX; 2]);
  // SAFETY: the invoker is the stand-in above.
  assert!(unsafe { commands::fill_keyed_lookup_record_header(5, &mut record) });
  assert_eq!(record, LookupRecordHeader([0x22_0000_0011, 0x33]));
}

#[test]
fn a_reference_that_may_be_zero_is_an_option() {
  answering(&[]);
  let weapon = WeaponGuid([3, 4]);
  // SAFETY: the invoker is the stand-in above.
  assert_eq!(
    unsafe { commands::remove_weapon_from_ped_by_guid(Ped([1, 2]), Some(&weapon), 9) },
    4
  );
  // SAFETY: as above.
  unsafe { commands::remove_weapon_from_ped_by_guid(Ped([1, 2]), None, 9) };
  assert_eq!(calls()[1], (REMOVE_WEAPON_FROM_PED_BY_GUID, vec![1, 2, 0, 9]));
}

const WAIT_FOR_CLOCK_DELAY_ASYNC: u64 = 0x61AF_CD52_5911_DC6C;

/// A source of the stand-in's: its token is the cell it says, and it counts how often it was cancelled.
struct Stood {
  cancels: AtomicU32,
}

impl Source for Stood {
  fn token(&self) -> u64 {
    0x5000
  }

  fn cancel(&self) {
    self.cancels.fetch_add(1, Ordering::Relaxed);
  }
}

thread_local! {
  /// The source made last, kept as a host keeps one for the task of its command.
  static KEPT: RefCell<Option<Arc<Stood>>> = const { RefCell::new(None) };
}

fn make() -> Option<Arc<dyn Source>> {
  let made = Arc::new(Stood {
    cancels: AtomicU32::new(0),
  });
  KEPT.set(Some(made.clone()));
  Some(made)
}

#[test]
fn an_async_command_takes_the_token_of_a_source_or_none() {
  // Set by whichever test runs first: this is the one that makes sources.
  let _ = vi_natives::set_sources(make);
  answering(&[0x7000]);
  // SAFETY: the invoker is the stand-in above.
  let task = unsafe { commands::wait_for_clock_delay_async(1, 20000, CancellationToken::NONE, 46) };
  assert_eq!(task.0, [0x7000]);

  let source = CancellationSource::new().expect("the stand-in makes one");
  // SAFETY: as above.
  unsafe { commands::wait_for_clock_delay_async(1, 20000, source.token(), 46) };
  assert_eq!(
    calls(),
    [
      (WAIT_FOR_CLOCK_DELAY_ASYNC, vec![1, 20000, 0, 46]),
      (WAIT_FOR_CLOCK_DELAY_ASYNC, vec![1, 20000, 0x5000, 46]),
    ]
  );

  let kept = KEPT.take().expect("the source made above");
  let (other, weak) = (source.clone(), source.downgrade());
  source.cancel();
  other.cancel();
  weak.cancel();
  assert_eq!(kept.cancels.load(Ordering::Relaxed), 3);

  // What does not keep a source cancels nothing once the others have let go of it.
  drop((source, other));
  let alone = Arc::downgrade(&kept);
  drop(kept);
  weak.cancel();
  assert!(alone.upgrade().is_none());
}

/// A task of the stand-in's, which has ended with one cell of result.
struct Ended;

impl HeldTask for Ended {
  fn status(&self) -> Option<u8> {
    Some(5)
  }

  fn result(&self, cells: &mut [u64]) -> bool {
    cells.fill(0x1234);
    true
  }

  fn boxed(&self) -> Option<vi_natives::Boxed> {
    Some(vi_natives::Boxed::Null)
  }
}

/// The stand-in holds the task of the cell 0x7000, names one type by its hash, and knows one index for a task's.
fn tasks() -> TaskHost {
  TaskHost {
    adopt: |cell| (cell == 0x7000).then(|| Arc::new(Ended) as Arc<dyn HeldTask>),
    type_index: |hash| (hash == 0x50C4_00F3_3D4A_0D55).then_some(1303),
    type_of: |index| {
      (index == 1303).then_some(TaskType {
        result_is_reference: false,
      })
    },
  }
}

#[test]
fn a_task_is_asked_of_the_host_and_its_type_named_by_the_host_s_index() {
  // Set by whichever test runs first: this is the one that asks for tasks.
  let _ = vi_natives::set_tasks(tasks());
  let held = vi_natives::adopt(0x7000).expect("the stand-in holds it");
  let mut cells = [0; 1];
  assert!(held.result(&mut cells));
  assert_eq!((held.status(), cells), (Some(5), [0x1234]));
  assert!(vi_natives::adopt(0x7001).is_none());

  assert_eq!(vi_natives::type_index(TaskOf::Ped), Some(1303));
  // The VM's own task is named the same in every script, and a type the host cannot name is not named.
  assert_eq!(vi_natives::type_index(TaskOf::Nothing), Some(PLAIN_TASK));
  assert_eq!(vi_natives::type_index(TaskOf::Vehicle), None);
  assert_eq!(vi_natives::type_of(1303).map(|ty| ty.result_is_reference), Some(false));
  assert_eq!(vi_natives::type_of(12), None);
}

#[test]
fn every_command_that_returns_a_task_says_what_of_and_takes_a_token_and_last_an_index() {
  let returns_task = |native: &&vi_natives::NativeInfo| {
    matches!(
      native.ret,
      Some(Value::Opaque {
        name: "managedTask",
        ..
      })
    )
  };
  let asynchronous: Vec<_> = NATIVES.iter().filter(returns_task).collect();
  assert_eq!(asynchronous.len(), 50);
  assert_eq!(NATIVES.iter().filter(|native| native.task.is_some()).count(), 50);
  let index = Param::Value(Value::Int { bits: 32, signed: true });
  for native in asynchronous {
    let of = native
      .task
      .unwrap_or_else(|| panic!("{} says what its task is of", native.name));
    let tokens = native
      .params
      .iter()
      .filter(|parameter| parameter.param == Param::Value(Value::CancellationToken));
    assert_eq!(tokens.count(), 1, "{}", native.name);
    assert_eq!(
      native.params.last().map(|last| last.param),
      Some(index),
      "{}",
      native.name
    );
    // Every kind but the VM's own task has a type, which a script names by an index.
    let typed = vi_natives::TASK_TYPES.iter().any(|(kind, _)| *kind == of);
    assert_eq!(typed, of != TaskOf::Nothing, "{}", native.name);
  }
  assert_eq!(vi_natives::TASK_TYPES.len(), 14);
  assert_eq!(
    TaskOf::Appearance.result(),
    TaskResult::Value {
      value: Value::Opaque {
        name: "characterAppearanceHandle",
        cells: 2
      },
      bytes: 12
    }
  );
  assert_eq!(TaskOf::VehicleRatings.result(), TaskResult::Boxed);
}
