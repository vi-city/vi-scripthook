use std::collections::HashSet;

use vi_js::declare;
use vi_natives::{NativeInfo, signature::Param};

fn native(name: &str) -> &'static NativeInfo {
  vi_natives::NATIVES
    .iter()
    .find(|native| native.name == name)
    .unwrap_or_else(|| panic!("the prototypes have {name}"))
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
    "getEntityCoords(entity: Entity | null, reservedFlag: boolean): Vector3"
  );
  assert_eq!(declared("GET_CLOCK_HOURS"), "getClockHours(): number");
  assert_eq!(
    declared("SET_CLOCK_TIME"),
    "setClockTime(hour: number, minute: number, second: number, notify: boolean): void"
  );
  assert_eq!(declared("GET_LOCAL_PLAYER_PED"), "getLocalPlayerPed(): Ped | null");
  assert_eq!(
    declared("GET_ENTITY_MODEL_ID"),
    "getEntityModelId(entity: Entity | null): bigint"
  );
  assert_eq!(
    declared("CONJUGATE_QUATERNION"),
    "conjugateQuaternion(rotation: Vector4): Vector4"
  );
  // A record a script only carries is taken as it is given.
  assert_eq!(
    declared("TASK_ENTER_COVER"),
    "taskEnterCover(parameters: EnterCoverParameters | null): void"
  );
}

#[test]
fn what_a_command_writes_through_references_is_declared_as_an_array() {
  assert_eq!(
    declared("GET_KEYED_RECORD_STATE_DWORDS"),
    "getKeyedRecordStateDwords(lookupKey: number): [boolean, KeyedRecordState]"
  );
  assert_eq!(
    declared("GET_MODEL_DIMENSIONS"),
    "getModelDimensions(modelKey: bigint | number): [Vector3, Vector3]"
  );
  assert_eq!(
    declared("GET_WATER_HEIGHT"),
    "getWaterHeight(position: Vector3): [boolean, number]"
  );
  assert_eq!(
    declared("GET_POSIX_TIME"),
    "getPosixTime(): [number, number, number, number, number, number]"
  );
  // What the command reads first is passed. The one value it gives is that value, not an array of it.
  assert_eq!(
    declared("SET_HOUR_IN_EPOCH_SECONDS"),
    "setHourInEpochSeconds(epochSeconds: number | null, hour: number): number"
  );
}

#[test]
fn what_may_be_zero_takes_null_and_may_be_left_out_at_the_end() {
  assert_eq!(declared("GET_HASH_KEY"), "getHashKey(text?: string | null): number");
  // The weapon is only read, and comes before a value that must be passed.
  assert_eq!(
    declared("REMOVE_WEAPON_FROM_PED_BY_GUID"),
    "removeWeaponFromPedByGuid(ped: Ped | null, weapon: WeaponGuid | null, reason: number | bigint): number"
  );
}

#[test]
fn a_command_that_takes_a_raw_pointer_has_no_signature_unless_the_pointer_may_be_zero() {
  assert_eq!(declare::signature(native("APPLY_LINKED_ENTRIES_FOR_DESCRIPTOR")), None);
  assert_eq!(
    declared("TEXT_LABEL_TO_STRING"),
    "textLabelToString(label: null, reserved: bigint | number): bigint"
  );
}

#[test]
fn a_parameter_is_moved_off_a_word_typescript_keeps() {
  assert_eq!(
    declared("START_SCRIPT_WITH_MANAGED_ARGUMENTS"),
    "startScriptWithManagedArguments(scriptKey: bigint | number, arguments_: ManagedArray): number"
  );
}

#[test]
fn the_types_are_those_the_signatures_name() {
  let all = declare::types(vi_natives::NATIVES);
  assert!(all.contains("type Vector3 = { x: number; y: number; z: number };\n"));
  assert!(all.contains("type KeyedRecordState = { first: number; second: number; flags: number };\n"));
  assert!(all.contains(
    "/** `ped`: 32 hex digits, as a command gave it. `null` is one that is all zero. */\ntype Ped = string;\n"
  ));
  assert!(all.contains("/** `blip`: 16 hex digits, as a command gave it. */\ntype Blip = string;\n"));
  // JavaScript has an `Object` of its own.
  assert!(all.contains("type GameObject = string;\n"));
  assert!(!all.contains("type Object "));

  let one = declare::types([native("GET_LOCAL_PLAYER_PED")]);
  assert!(one.contains("type Ped = string;\n"));
  assert!(!one.contains("type Blip "));
}

#[test]
fn every_command_has_a_name_of_its_own_and_a_signature_unless_it_takes_a_raw_pointer() {
  let mut names = HashSet::new();
  for native in vi_natives::NATIVES {
    assert!(names.insert(declare::name(native)), "{} twice", declare::name(native));
    let raw = native
      .params
      .iter()
      .any(|parameter| parameter.param == Param::Pointer && !parameter.nullable);
    assert_eq!(declare::signature(native).is_none(), raw, "{}", native.name);
  }
}
