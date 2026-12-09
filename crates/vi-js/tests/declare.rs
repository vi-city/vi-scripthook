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
    declared("COPY_VM_STRING_TO_BUFFER"),
    "copyVmStringToBuffer(text: string, byteLength: number): Uint8Array"
  );
  assert_eq!(
    declared("STAT_ID_GET_VALUE_BYTES"),
    "statIdGetValueBytes(statId: StatId | null, byteLength: number): [boolean, Uint8Array]"
  );
  assert_eq!(
    declared("COPY_SHARED_STATE_24_BYTES"),
    "copySharedState24Bytes(): [boolean, SharedState24]"
  );
  assert_eq!(
    declared("TRY_GET_GAME_CONFIG_16_BYTE_VALUE"),
    "tryGetGameConfig16ByteValue(configKey: number | bigint, fieldKey: number | bigint): [boolean, Guid128 | null]"
  );
  assert_eq!(
    declared("TRY_GET_KEYED_RECORD_DATA_34"),
    "tryGetKeyedRecordData34(entryKey: number | bigint): [boolean, KeyedRecordData]"
  );
  assert_eq!(
    declared("EVENTS_UI_PEEK_MESSAGE"),
    "eventsUiPeekMessage(queueHash: number | bigint): [boolean, UiQueueMessage]"
  );
  assert_eq!(
    declared("TRY_GET_PED_ITEM_INTERACTION_TASK_STATE_DATA"),
    "tryGetPedItemInteractionTaskStateData(ped: Ped | null): [boolean, InteractionTargetState]"
  );
  assert_eq!(
    declared("TRY_GET_PLAYER_COMPONENT_STATE_DATA"),
    "tryGetPlayerComponentStateData(player: number): [boolean, InteractionTargetState]"
  );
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
    "getWaterHeight(position: Vector3Like): [boolean, number]"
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
fn native_input_records_have_typed_parameters() {
  assert_eq!(
    declared("TRY_SET_SPATIAL_CONTEXT_POSITION_PAIR"),
    "trySetSpatialContextPositionPair(positions?: SpatialContextPositions | null): boolean"
  );
  assert_eq!(
    declared("TRY_RESOLVE_ENTITY_FROM_RECORD_KEY"),
    "tryResolveEntityFromRecordKey(recordGuid?: Guid128 | null): [boolean, Entity | null]"
  );
  assert_eq!(
    declared("GET_OBJECT_REFERENCE_LINKED_DWORD_8"),
    "getObjectReferenceLinkedDword8(objectReference?: GameObject | null): number"
  );
  assert_eq!(
    declared("APPLY_STAT_VALUE_WITH_KEY_TRIPLE"),
    "applyStatValueWithKeyTriple(statId: StatId | null, value: number): void"
  );
  assert_eq!(
    declared("TRY_GET_SPATIAL_MATCH_POSE"),
    "tryGetSpatialMatchPose(position: Vector3Like, headingRadians: number): [boolean, Vector3, number]"
  );
}

#[test]
fn native_dword_records_are_required_tuples() {
  let command = native("SUBMIT_PACKED_FOUR_ENTRY_REQUEST");
  assert_eq!(
    declare::signature(command).as_deref(),
    Some("(requestData: PackedFourEntryRequestData): void")
  );
  assert!(
    declare::types([command]).contains(
      "type PackedFourEntryRequestData = readonly [dword0: number, dword4: number, dword8: number, dword12: number, dword16: number, dword20: number];"
    )
  );
}

#[test]
fn camera_event_records_keep_fields_and_alignment_types_in_declarations() {
  assert_eq!(
    declared("SET_TIMED_OR_IMMEDIATE_CAMERA_STATE_RECORD"),
    "setTimedOrImmediateCameraStateRecord(state: CameraStateRecord, durationMilliseconds: number): void"
  );
  assert_eq!(
    declared("START_SKY_CAMERA_CHARACTER_SWITCH"),
    "startSkyCameraCharacterSwitch(parameters: SkyCameraSwitchParameters): void"
  );
  let event = native("SUBMIT_EVENT_START_EVENT");
  assert_eq!(
    declare::signature(event).as_deref(),
    Some("(eventData: EventStartData): void")
  );
  let types = declare::types([event]);
  assert!(types.contains("contentId: Guid128 | null;"));
  assert!(types.contains("type Guid128 = string"));
}

#[test]
fn native_embedded_records_are_declared() {
  assert_eq!(
    declared("SET_INTERACTION_ACTION_SETTINGS_AND_TEXT"),
    "setInteractionActionSettingsAndText(actionId: InteractionActionId, settings: InteractionActionSettings): void"
  );
  assert_eq!(
    declared("SUBMIT_VEHICLE_MANAGEMENT_EVENT"),
    "submitVehicleManagementEvent(eventData: VehicleManagementEventData): void"
  );
  let ui_event = native("SUBMIT_UI_STATE_EVENT");
  assert_eq!(
    declare::signature(ui_event).as_deref(),
    Some("(eventData: UiStateEventData): void")
  );
  let types = declare::types([ui_event]);
  assert!(types.contains("objectNames: readonly number[]; objectTextNames: readonly number[];"));
  assert!(types.contains("navigationId: bigint | number;"));
}

#[test]
fn native_descriptors_are_declared_with_their_dependent_types() {
  let linked = native("APPLY_LINKED_ENTRIES_FOR_DESCRIPTOR");
  let queued = native("TRY_QUEUE_DESCRIPTOR_REQUEST");
  let slot = native("SET_TASK_SLOT_TARGET_FROM_DESCRIPTOR");
  assert_eq!(
    declare::signature(linked).as_deref(),
    Some("(descriptor: LinkedEntriesDescriptor): void")
  );
  assert_eq!(
    declare::signature(queued).as_deref(),
    Some("(request: DescriptorQueueRequest): boolean")
  );
  assert_eq!(
    declare::signature(slot).as_deref(),
    Some("(taskSlot: number, target: TaskSlotTarget): void")
  );
  let types = declare::types([linked, queued, slot]);
  for ty in ["Guid128", "VolumeId", "Entity", "TaskSlotTarget"] {
    assert!(types.contains(&format!("type {ty} = ")));
  }
  assert!(types.contains("{ mode: 1; entity: Entity } | { mode: 2 | 3; position: Vector3Like }"));
}

#[test]
fn spatial_requests_declare_their_records_and_nested_keys() {
  let native = native("REQUEST_VOLUME_LOCK");
  assert_eq!(
    declare::signature(native).as_deref(),
    Some("(parameters: VolumeLockRequest): VolumeLockRequestId")
  );
  let types = declare::types([native]);
  assert!(types.contains("groupKeys: readonly number[]; overrideKeys: readonly number[];"));
  assert!(types.contains("type VolumeLockRequest = { collection: SpatialCollectionRequest;"));
  assert!(types.contains("type Entity = "));
  assert_eq!(
    declared("SUBMIT_ENTITY_OR_POSITION_SPATIAL_REQUEST"),
    "submitEntityOrPositionSpatialRequest(request: EntityOrPositionSpatialRequest): number"
  );
}

#[test]
fn shape_test_declares_an_entity_list_and_a_pollable_id() {
  let native = native("START_SHAPE_TEST_BOX_WITH_IGNORED_ENTITIES");
  assert_eq!(
    declare::signature(native).as_deref(),
    Some(
      "(position: Vector3Like, dimensions: Vector3Like, rotation: Vector3Like, ignoredEntities: readonly Entity[], rotationOrder: number, traceFlags: number, options: number): ShapeTestId"
    )
  );
  let types = declare::types([native]);
  assert!(types.contains("type Entity = "));
  assert!(types.contains("type ShapeTestId = "));
}

#[test]
fn task_requests_declare_actor_target_and_ik_position() {
  let melee = native("TASK_MELEE");
  let ik = native("INVERSE_KINEMATICS_POINT_AT");
  assert_eq!(
    declare::signature(melee).as_deref(),
    Some("(parameters: MeleeTaskParameters): boolean")
  );
  assert_eq!(
    declare::signature(ik).as_deref(),
    Some("(ped: Ped | null, parameters: IkPointAtParameters): void")
  );
  let types = declare::types([melee, ik]);
  assert!(types.contains("actor: Ped; target: Entity | null;"));
  assert!(types.contains("targetPosition: Vector3Like; target: Entity | null;"));
  assert!(types.contains("type Ped = Entity"));
}

#[test]
fn keyed_interaction_records_have_required_input_and_typed_writeback() {
  assert_eq!(
    declared("TRY_TRACK_KEYED_LOOKUP_RECORD"),
    "tryTrackKeyedLookupRecord(lookupRecord: TrackedLookupRecord, selector: number | bigint): boolean"
  );
  assert_eq!(
    declared("CAN_START_ITEM_INTERACTION"),
    "canStartItemInteraction(ped: Ped | null, interactionParameters: ItemInteractionStartParameters): [boolean, ItemInteractionStartParameters]"
  );
}

#[test]
fn world_sample_is_a_typed_output() {
  let native = native("FIND_RANDOM_WORLD_SAMPLE_AT_COORD");
  assert_eq!(
    declare::signature(native).as_deref(),
    Some("(position: Vector3Like): [boolean, WorldSample]")
  );
  assert!(declare::types([native]).contains("type WorldSample = { position: Vector3Like; angleDegrees: number };"));
}

#[test]
fn a_command_that_takes_a_raw_pointer_has_no_signature_unless_the_pointer_may_be_zero() {
  let without_adapter = NativeInfo {
    hash: 0,
    ..*native("SUBMIT_KEYED_SCRIPT_FIELD_REFERENCE")
  };
  assert_eq!(declare::signature(&without_adapter), None);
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
  assert!(all.contains("type Vector3Like = { x: number; y: number; z: number };\n"));
  assert!(all.contains("type KeyedRecordState = { first: number; second: number; flags: number };\n"));
  assert!(all.contains("type ScopedPlacement = { position: Vector3Like; heading: number };\n"));
  assert!(all.contains("type VolumeComponent30Data = { position: Vector3Like; key: number; status: boolean };\n"));
  assert!(all.contains("type KeyedRecordData = { key: number; position: Vector3Like; typeHash: number };\n"));
  assert!(all.contains("type UiQueueMessage = { eventHash: number; detail: number };\n"));
  let interaction = declare::types([native("TRY_GET_PED_INTERACTION_TASK_C9843C43")]);
  assert!(
    interaction
      .contains("type PedInteractionTask = { entity: Entity | null; guid: Guid128 | null; stateValue: number };\n")
  );
  assert!(interaction.contains("type Entity = "));
  assert!(interaction.contains("type Guid128 = "));
  let target = declare::types([native("TRY_GET_PLAYER_COMPONENT_STATE_DATA")]);
  assert!(target.contains(
    "type InteractionTargetState = { entity: Entity | null; relativePosition: Vector3Like; position: Vector3Like };\n"
  ));
  assert!(target.contains("type Entity = "));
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
fn every_command_has_names_of_its_own_and_a_signature_if_its_inputs_are_supported() {
  use vi_natives::{
    animation_command::{CREATE_DIRECTION, CREATE_EXTENDED},
    animation_component::{APPLY_FLOAT_PAIRS, APPLY_VECTORS},
    animation_record::CREATE_ANIMATION_RECORD,
    scoped_event::{ADVANCE_EVENT_CURSOR, DISPATCH_SCOPED_EVENT, ENQUEUE_TYPED_EVENT, TRIGGER_NETWORK_SCRIPT_EVENT},
    script_field::{
      SUBMIT_KEYED_SCRIPT_FIELD_REFERENCE, SUBMIT_SCRIPT_FIELD_REFERENCE, SUBMIT_UI_FIELD_REFERENCE,
      SUBMIT_UI_FIELD_REFERENCE_MODE_2,
    },
    script_table::{COPY_SCRIPT_TABLE_ENTRY, COPY_SCRIPT_TABLE_ENTRY_IF_AVAILABLE},
  };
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
    let typed_adapter = matches!(
      native.hash,
      CREATE_ANIMATION_RECORD
        | APPLY_VECTORS
        | APPLY_FLOAT_PAIRS
        | CREATE_DIRECTION
        | CREATE_EXTENDED
        | ADVANCE_EVENT_CURSOR
        | DISPATCH_SCOPED_EVENT
        | ENQUEUE_TYPED_EVENT
        | TRIGGER_NETWORK_SCRIPT_EVENT
        | SUBMIT_SCRIPT_FIELD_REFERENCE
        | SUBMIT_KEYED_SCRIPT_FIELD_REFERENCE
        | SUBMIT_UI_FIELD_REFERENCE
        | SUBMIT_UI_FIELD_REFERENCE_MODE_2
        | COPY_SCRIPT_TABLE_ENTRY
        | COPY_SCRIPT_TABLE_ENTRY_IF_AVAILABLE
    );
    assert_eq!(
      declare::signature(native).is_none(),
      raw && !typed_adapter,
      "{}",
      native.name
    );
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
