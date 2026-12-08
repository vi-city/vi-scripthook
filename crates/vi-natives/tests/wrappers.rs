// The stand-in for the game reads and writes through the pointers a wrapper passes, as a handler does.
#![allow(unsafe_code)]

use std::{
  cell::RefCell,
  ffi::{CStr, c_char},
};

use vi_natives::{Entity, Ped, Vector3, clock, entity, misc, player};

const GET_CLOCK_HOURS: u64 = 0x3D4E_6E66_37D3_0DF7;
const GET_ENTITY_COORDS: u64 = 0x6C66_0BB2_5792_A0F9;
const GET_HASH_KEY: u64 = 0x36D4_0BF6_D8EA_1B16;
const GET_MODEL_DIMENSIONS: u64 = 0x2FAB_5818_2347_222A;
const GET_POSIX_TIME: u64 = 0x587B_1BAA_6FCC_752B;

thread_local! {
  static RESULT: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
  static CALLS: RefCell<Vec<(u64, Vec<u64>)>> = const { RefCell::new(Vec::new()) };
}

/// Records the call and answers with the cells the test set; for two commands, does what their handlers do with
/// the pointers they are given.
unsafe fn game(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  CALLS.with_borrow_mut(|calls| calls.push((hash, args.to_vec())));
  RESULT.with_borrow(|result| ret.copy_from_slice(&result[..ret.len()]));
  // SAFETY: the wrappers under test pass pointers to live values of these layouts, which is what is being tested.
  unsafe {
    match hash {
      GET_HASH_KEY => {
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
        // A whole vector through the first pointer, as a handler mislabelled in the catalog would write.
        *(args[0] as *mut [i32; 4]) = [7, 111, 222, 333];
        *(args[1] as *mut i32) = 8;
        *(args[2] as *mut i32) += 1;
      }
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
  let position = Vector3 {
    x: 1.5,
    y: -2.0,
    z: 30.0,
  };
  answering(&position.to_cells());
  let ped = Entity::from_cells([0xAAAA, 0xBBBB]).expect("not the null reference");
  // SAFETY: the invoker is the stand-in above.
  assert_eq!(unsafe { entity::get_entity_coords(ped, true) }, position);
  assert_eq!(calls(), [(GET_ENTITY_COORDS, vec![0xAAAA, 0xBBBB, 1])]);

  answering(&[14]);
  // SAFETY: as above.
  assert_eq!(unsafe { clock::get_clock_hours() }, 14);
  assert_eq!(calls(), [(GET_CLOCK_HOURS, vec![])]);
}

#[test]
fn the_null_reference_is_no_handle() {
  answering(&[0, 0]);
  // SAFETY: the invoker is the stand-in above.
  assert_eq!(unsafe { player::player_ped_id() }, None);
  answering(&[7, 9]);
  // SAFETY: as above.
  assert_eq!(unsafe { player::player_ped_id() }, Ped::from_cells([7, 9]));
  assert_eq!(Ped::from_cells([7, 9]).map(Ped::to_cells), Some([7, 9]));
}

#[test]
fn a_string_reaches_the_handler_the_way_the_game_reads_one() {
  answering(&[]);
  // SAFETY: the invoker is the stand-in above.
  assert_eq!(unsafe { misc::get_hash_key(c"adder") }, 5);
}

#[test]
fn values_a_command_writes_through_pointers_come_back() {
  answering(&[]);
  let (mut minimum, mut maximum) = (Vector3::default(), Vector3::default());
  // SAFETY: the invoker is the stand-in above.
  unsafe { misc::get_model_dimensions(0x1234, &mut minimum, &mut maximum) };
  assert_eq!(minimum, Vector3 { x: 1.0, y: 2.0, z: 3.0 });
  assert_eq!(maximum, Vector3 { x: 4.0, y: 5.0, z: 6.0 });
  assert_eq!(calls()[0].1[0], 0x1234);
}

#[test]
fn an_unchecked_pointer_is_read_and_written_through_room_for_a_vector() {
  answering(&[]);
  let entity = Entity::from_cells([1, 2]).expect("not the null reference");
  let (mut month, mut day, mut hour, mut minute) = (0, 0, 10, 40);
  // SAFETY: the invoker is the stand-in above.
  unsafe { clock::get_posix_time(&mut month, &mut day, &mut hour, &mut minute, entity) };
  assert_eq!((month, day, hour, minute), (7, 8, 11, 40));
}
