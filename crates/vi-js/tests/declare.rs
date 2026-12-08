use std::collections::HashSet;

use vi_js::declare;
use vi_natives::{NativeInfo, signature::Param};

fn native(name: &str) -> &'static NativeInfo {
  vi_natives::NATIVES
    .iter()
    .find(|native| native.name == name)
    .unwrap_or_else(|| panic!("the catalog has {name}"))
}

fn declared(name: &str) -> String {
  let native = native(name);
  let signature = declare::signature(native).unwrap_or_else(|| panic!("a script can call {name}"));
  format!("{}{signature}", declare::name(native))
}

#[test]
fn values_are_declared_as_a_script_passes_and_gets_them() {
  assert_eq!(
    declared("GET_ENTITY_COORDS"),
    "getEntityCoords(entity: Entity | null, alive: boolean): Vector3"
  );
  assert_eq!(declared("GET_CLOCK_HOURS"), "getClockHours(): number");
  assert_eq!(
    declared("SET_CLOCK_TIME"),
    "setClockTime(hour: number, minute: number, second: number, notify: boolean): void"
  );
  assert_eq!(declared("PLAYER_PED_ID"), "playerPedId(): Entity | null");
  assert!(declared("GET_HASH_KEY").starts_with("getHashKey("));
  assert!(declared("GET_HASH_KEY").ends_with(": string): number"));
  assert!(declared("GET_ENTITY_MODEL").ends_with("): bigint"));
}

#[test]
fn what_a_command_writes_through_pointers_is_declared_as_an_array() {
  let dimensions = declared("GET_MODEL_DIMENSIONS");
  assert!(
    dimensions.ends_with(": bigint | number): [Vector3, Vector3]"),
    "{dimensions}"
  );
  // Its entity is what the patches make of two cells the catalog took for a vector.
  assert_eq!(
    declared("GET_ENTITY_QUATERNION"),
    "getEntityQuaternion(entity: Entity | null): [number, number, number, number]"
  );
  let water = declared("GET_WATER_HEIGHT");
  assert!(water.ends_with(": Vector3): [boolean, number]"), "{water}");
}

#[test]
fn a_pointer_nobody_checked_takes_a_value_that_may_be_left_out_at_the_end() {
  assert_eq!(
    declared("GET_ACTUAL_SCREEN_RESOLUTION"),
    "getActualScreenResolution(x?: number | null, y?: number | null): [number, number]"
  );
  // Its pointers come before a value that must be passed.
  assert_eq!(
    declared("GET_POSIX_TIME"),
    "getPosixTime(month: number | null, day: number | null, hour: number | null, minute: number | null, \
     entity4: Entity | null): [number, number, number, number]"
  );
}

#[test]
fn a_command_that_takes_a_raw_pointer_has_no_signature() {
  assert_eq!(declare::signature(native("TASK_ENTER_COVER")), None);
}

#[test]
fn every_command_has_a_name_of_its_own_and_a_signature_unless_it_takes_a_raw_pointer() {
  let mut names = HashSet::new();
  for native in vi_natives::NATIVES {
    assert!(names.insert(declare::name(native)), "{} twice", declare::name(native));
    let raw = native.params.iter().any(|(_, param)| *param == Param::Pointer);
    assert_eq!(declare::signature(native).is_none(), raw, "{}", native.name);
  }
}
