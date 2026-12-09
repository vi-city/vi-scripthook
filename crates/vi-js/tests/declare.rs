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
    declared("TRY_GET_PED_INTERACTION_TASK_C9843C43"),
    "tryGetPedInteractionTaskC9843c43(ped: Ped | null): [boolean, PedInteractionTask]"
  );
  assert_eq!(
    declared("TRY_GET_PED_INTERACTION_TASK_E4B1CF68"),
    "tryGetPedInteractionTaskE4b1cf68(ped: Ped | null): [boolean, PedInteractionTask]"
  );
  assert_eq!(
    declared("TRY_GET_VOLUME_COMPONENT_30_DATA"),
    "tryGetVolumeComponent30Data(volume: VolumeId): [boolean, VolumeComponent30Data]"
  );
  assert_eq!(
    declared("TRY_GET_SCOPED_PROP_PLACEMENT"),
    "tryGetScopedPropPlacement(propKey: number | bigint, placementKey: number | bigint): [boolean, ScopedPlacement]"
  );
  assert_eq!(
    declared("TRY_GET_SCOPED_SCENARIO_PLACEMENT"),
    "tryGetScopedScenarioPlacement(scenarioKey: number | bigint, placementKey: number | bigint): [boolean, ScopedPlacement]"
  );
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
  assert_eq!(declare::signature(native("COPY_VM_STRING_TO_BUFFER")), None);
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
  assert!(all.contains("type ScopedPlacement = { position: Vector3; heading: number };\n"));
  assert!(all.contains("type VolumeComponent30Data = { position: Vector3; key: number; status: boolean };\n"));
  let interaction = declare::types([native("TRY_GET_PED_INTERACTION_TASK_C9843C43")]);
  assert!(
    interaction
      .contains("type PedInteractionTask = { entity: Entity | null; guid: Guid128 | null; stateValue: number };\n")
  );
  assert!(interaction.contains("type Entity = "));
  assert!(interaction.contains("type Guid128 = "));
  assert!(
    all.contains("/** `blip`: 16 hex digits, as a command gave it. */\ntype Blip = string & GameType<\"blip\">;\n")
  );
  // JavaScript has an `Object` of its own.
  assert!(all.contains("type GameObject = Entity & GameType<\"object\">;\n"));
  assert!(!all.contains("type Object "));

  let one = declare::types([native("GET_LOCAL_PLAYER_PED")]);
  assert!(!one.contains("type Blip "));
  assert!(!one.contains("type Vehicle "));
}

#[test]
fn a_type_is_a_string_the_editor_tells_from_the_others_and_takes_for_the_type_it_extends() {
  // A ped is declared with the entity it is one of, though the command names the ped only.
  let types = declare::types([native("GET_LOCAL_PLAYER_PED")]);
  assert!(
    types
      .contains("type GameType<Name extends string> = { readonly [__gameType]: { readonly [Key in Name]: true } };\n")
  );
  assert!(types.contains(concat!(
    "/** `entity`: 32 hex digits, as a command gave it. `null` is one that is all zero. */\n",
    "type Entity = string & GameType<\"entity\">;\n"
  )));
  assert!(types.contains(concat!(
    "/** `ped`: 32 hex digits, as a command gave it. `null` is one that is all zero. Taken wherever `Entity` is. */\n",
    "type Ped = Entity & GameType<\"ped\">;\n"
  )));
  assert_eq!(
    vi_natives::SUBTYPES,
    [("object", "entity"), ("ped", "entity"), ("vehicle", "entity")]
  );
}

#[test]
fn a_command_has_its_aliases_as_other_names() {
  assert_eq!(declare::aliases(native("GET_LOCAL_PLAYER_PED")), ["playerPedId"]);
  assert_eq!(declare::aliases(native("GET_ENTITY_COORDS")), [""; 0]);
}

#[test]
fn every_command_has_names_of_its_own_and_a_signature_unless_it_takes_a_raw_pointer() {
  let mut names = HashSet::new();
  for native in vi_natives::NATIVES {
    assert!(names.insert(declare::name(native)), "{} twice", declare::name(native));
    for alias in declare::aliases(native) {
      assert!(names.insert(alias.clone()), "{alias} twice");
    }
    let raw = native
      .params
      .iter()
      .any(|parameter| parameter.param == Param::Pointer && !parameter.nullable);
    assert_eq!(declare::signature(native).is_none(), raw, "{}", native.name);
  }
}

#[test]
fn an_async_command_gives_a_promise_of_what_its_task_is_of_and_is_there_raw_too() {
  // Neither the token nor the index of the task's type is passed: a signal may be, last.
  assert_eq!(
    declared("WAIT_FOR_CLOCK_DELAY_ASYNC"),
    "waitForClockDelayAsync(clockMode: number, delayMilliseconds: number, signal?: AbortSignal | null): \
     Promise<void>"
  );
  assert_eq!(
    declared("CLONE_PED_ASYNC"),
    "clonePedAsync(sourcePed: Ped | null, copyOptionA: boolean, copyOptionB: boolean, reserved: bigint | number, \
     copyOptionC: boolean, signal?: AbortSignal | null): Promise<Ped | null>"
  );
  assert!(declared("TEXT_BLOCK_REQUEST_ASYNC").ends_with("): Promise<boolean>"));
  assert!(declared("REQUEST_MODEL_ASYNC").ends_with("): Promise<bigint>"));
  assert!(declared("GET_VEHICLE_RATINGS_ASYNC").ends_with("): Promise<bigint[] | null>"));

  // The token is a signal, or `null` whatever the prototypes say of it.
  let wait = native("WAIT_FOR_CLOCK_DELAY_ASYNC");
  assert_eq!(
    declare::raw_signature(wait).as_deref(),
    Some(
      "(clockMode: number, delayMilliseconds: number, cancellationToken: AbortSignal | null, taskTypeIndex: number): \
       ManagedTask"
    )
  );
  assert_eq!(declare::raw_name(&declare::name(wait)), "waitForClockDelayAsync_raw");
  assert_eq!(declare::raw_signature(native("GET_CLOCK_HOURS")), None);

  // What a task gives is declared, and the task is an object of its own: not a value a script carries.
  let types = declare::types([native("REQUEST_PED_OUTFIT_ASYNC")]);
  assert!(types.contains("type CharacterAppearanceHandle = string & GameType<\"characterAppearanceHandle\">;"));
  assert!(types.contains("interface ManagedTask {"));
  assert!(!types.contains("type ManagedTask ="));
  assert!(!declare::types([native("GET_CLOCK_HOURS")]).contains("ManagedTask"));
}
