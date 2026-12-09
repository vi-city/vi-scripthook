//! How a command looks to a script, in TypeScript's notation: its name on `natives`, what it takes and what it
//! gives. Written from the same signatures, by the same rules, as `bridge` passes values by.

use std::collections::{BTreeMap, BTreeSet};

use vi_natives::{
  NativeInfo,
  signature::{Access, InputRecord, ManagedOutput, Param, Value},
};

use crate::bridge;

const BUILTIN_TYPES: &str = "\
type Vector2 = { x: number; y: number };
type Vector3 = { x: number; y: number; z: number };
/** Four numbers: a quaternion is one. */
type Vector4 = { x: number; y: number; z: number; w: number };
type KeyedRecordState = { first: number; second: number; flags: number };
type ScopedPlacement = { position: Vector3; heading: number };
type VolumeComponent30Data = { position: Vector3; key: number; status: boolean };
type KeyedRecordData = { key: number; position: Vector3; typeHash: number };
type KeyCodeInfo = { key: number; codes: number[] };
type ScopedRecordQueryResult = { initialized: boolean; value: number; tag: number };
type TaggedParameterKind = 7 | 8 | 10 | 11 | 12 | 13 | 14 | 15;
type TaggedParameterWords<N extends number> = readonly number[] & { readonly length: N };
type TaggedParameterResult =
  | { kind: 7 | 10 | 13; words: TaggedParameterWords<48> }
  | { kind: 8; words: TaggedParameterWords<12> }
  | { kind: 11; words: TaggedParameterWords<8> }
  | { kind: 12; words: TaggedParameterWords<20> }
  | { kind: 14; words: TaggedParameterWords<16> }
  | { kind: 15; words: TaggedParameterWords<2> };
type ScriptContextFlagGroup = { flags64: bigint; flags32: number };
type ScriptContextSlotFlags = {
  flags: number;
  groups: readonly [ScriptContextFlagGroup, ScriptContextFlagGroup, ScriptContextFlagGroup];
  extraFlags: number;
};
type UiQueueMessage = { eventHash: number; detail: number };
type SharedState24 = { dword0: number; dword4: number; dword8: number };
type WorldSample = { position: Vector3; angleDegrees: number };
type FactionTraceInfo = {
  key: number; relatedEntity: Entity | null; traceType: number; entryIds: number[]; position: Vector3;
  value56: number; value60: number; flag64: boolean; flag65: boolean;
  elapsedTicks68: number; elapsedTicks72: number; dword76: number; byte80: number;
};
type CombatContextData = {
  position: Vector3; mode: number; scalar20: number; scalar40: number;
  words: { [byteOffset: number]: number };
  entries80: number[]; entries88: number[]; entries104: number[];
};
type VariantRegistryArrays = { entries0: number[]; entries8: number[]; entries16: number[] };
type OutfitItemCounters = { category8: number; category12: number; category16: number; category20: number };
type OutfitCollectionCounts = OutfitItemCounters & { items: Array<{ entryId: number; word4: number }> };
type ItemInteractionStartParameters = {
  interactionKey: number; cachedInteractionId: number; dword12: number; dword52: number;
  options: readonly [byte62: number, byte63: number, byte64: number, byte65: number, byte66: number];
};
type SpatialContextPositions = { primary: Vector3; secondary: Vector3 };
type InteractionActionSettings = {
  fields: readonly [dword0: number, dword4: number, dword8: number, dword12: number]; text: string | null;
};
type VehicleManagementEventData = {
  actionType: number; actionSubtype: number; vehicleName: number; vehicleLabels: readonly number[];
};
type UiStateEventData = {
  uiType: number; uiSubtype: number; objectNames: readonly number[]; objectTextNames: readonly number[];
  navigationId: bigint | number;
};
type CameraStateRecord = readonly [float0: number, float4: number, float8: number, floatC: number, float10: number, float14: number, float18: number, float1C: number];
type SkyCameraSwitchParameters = {
  origin: Vector3; destination: Vector3; sourceModelKey: bigint | number; destinationModelKey: bigint | number;
  float30: number; byte34: number; byte35: number; options: number; switchType: number;
};
declare const __gameType: unique symbol;
/**
 * What tells a value of one of the game's types from a plain string, and from a value of another type. It is there
 * for the editor only: when a script runs, the value is the string a command gave.
 */
type GameType<Name extends string> = { readonly [__gameType]: { readonly [Key in Name]: true } };
";

/// Names a parameter cannot have in TypeScript.
const RESERVED: [&str; 12] = [
  "arguments",
  "class",
  "default",
  "delete",
  "enum",
  "eval",
  "function",
  "in",
  "new",
  "this",
  "var",
  "with",
];

/// The type a type of the prototypes extends: a ped is an entity.
fn extended(ty: &str) -> Option<&'static str> {
  let found = vi_natives::SUBTYPES.iter().find(|(narrower, _)| *narrower == ty);
  found.map(|(_, wider)| *wider)
}

/// The types the signatures of `natives` name: built-in types, and a type for every type of the prototypes that a
/// script only carries from one command to another. Each is a string the editor tells from the others, and takes
/// for the type it extends: a `Ped` is passed where an `Entity` is taken, a `Vehicle` is not passed for a `Ped`.
pub fn types<'a>(natives: impl IntoIterator<Item = &'a NativeInfo>) -> String {
  let mut carried = BTreeMap::new();
  let mut dwords = BTreeMap::new();
  let mut input_records = BTreeSet::new();
  let mut has_ped_interaction_task = false;
  let mut has_interaction_target_state = false;
  let mut has_event_start_data = false;
  let mut note_opaque = |name, cells| {
    // A type is declared with the types it extends, which its own declaration names.
    let mut ty = Some(name);
    while let Some(name) = ty {
      carried.insert(type_name(name), (name, cells));
      ty = extended(name);
    }
  };
  let mut note = |value| match value {
    Value::Opaque { name, cells } => note_opaque(name, cells),
    Value::Dwords { name, count } => {
      dwords.insert(name, count);
    }
    Value::PedInteractionTask => {
      has_ped_interaction_task = true;
      note_opaque("entity", 2);
      note_opaque("guid128", 2);
    }
    Value::InteractionTargetState => {
      has_interaction_target_state = true;
      note_opaque("entity", 2);
    }
    Value::EventStartData => {
      has_event_start_data = true;
      note_opaque("guid128", 2);
    }
    _ => {}
  };
  for native in natives {
    native.ret.into_iter().for_each(&mut note);
    for parameter in native.params {
      match parameter.param {
        Param::Value(value) | Param::Reference { pointee: value, .. } => note(value),
        Param::InputRecord(record) => {
          input_records.insert(record);
          input_record_dependencies(record).iter().copied().for_each(&mut note);
        }
        Param::ShapeTestEntityList | Param::EntityReference => note(Value::Opaque {
          name: "entity",
          cells: 2,
        }),
        _ => {}
      }
    }
  }
  let mut text = String::from(BUILTIN_TYPES);
  append_input_record_types(&mut text, &input_records);
  if has_event_start_data {
    text.push_str(
      "type EventStartData = {\n  triggerType: number; contentId: Guid128 | null; eventVariant: number; eventType: number;\n  eventSubtype: number; playthroughId: bigint | number; missionGiver: number; launchMethod: number; vehicleName: number;\n};\n",
    );
  }
  for (name, count) in dwords {
    let fields: Vec<String> = (0..count).map(|index| format!("dword{}: number", index * 4)).collect();
    text.push_str(&format!(
      "type {} = readonly [{}];\n",
      type_name(name),
      fields.join(", ")
    ));
  }
  if has_ped_interaction_task {
    text.push_str("type PedInteractionTask = { entity: Entity | null; guid: Guid128 | null; stateValue: number };\n");
  }
  if has_interaction_target_state {
    text.push_str(
      "type InteractionTargetState = { entity: Entity | null; relativePosition: Vector3; position: Vector3 };\n",
    );
  }
  append_carried_types(&mut text, carried);
  text
}

fn append_carried_types(text: &mut String, carried: BTreeMap<String, (&str, u8)>) {
  for (alias, (name, cells)) in carried {
    let digits = u32::from(cells) * 16;
    let none = if cells >= 2 {
      " `null` is one that is all zero."
    } else {
      ""
    };
    let (also, base) = match extended(name) {
      Some(wider) => (format!(" Taken wherever `{}` is.", type_name(wider)), type_name(wider)),
      None => (String::new(), "string".to_owned()),
    };
    text.push_str(&format!(
      "/** `{name}`: {digits} hex digits, as a command gave it.{none}{also} */\n\
       type {alias} = {base} & GameType<\"{name}\">;\n"
    ));
  }
}

fn input_record_dependencies(record: InputRecord) -> &'static [Value] {
  const GUID: Value = Value::Opaque {
    name: "guid128",
    cells: 2,
  };
  const ENTITY: Value = Value::Opaque {
    name: "entity",
    cells: 2,
  };
  match record {
    InputRecord::LinkedEntriesDescriptor => &[GUID],
    InputRecord::DescriptorQueueRequest => &[
      GUID,
      Value::Opaque {
        name: "volumeId",
        cells: 1,
      },
    ],
    InputRecord::TaskSlotTarget
    | InputRecord::EntityOrPositionSpatialRequest
    | InputRecord::SpatialCollectionRequest
    | InputRecord::VolumeLockRequest
    | InputRecord::IkPointAtParameters
    | InputRecord::RenderRecordParameters
    | InputRecord::PhysicalAttachmentParameters
    | InputRecord::ObjectComponentSpatialDescriptor
    | InputRecord::ScopedRecordQueryParameters => &[ENTITY],
    InputRecord::MeleeTaskParameters => &[ENTITY, Value::Opaque { name: "ped", cells: 2 }],
    InputRecord::TransportEntryParameters => &[
      ENTITY,
      Value::Opaque { name: "ped", cells: 2 },
      Value::Opaque {
        name: "vehicle",
        cells: 2,
      },
    ],
    _ => &[],
  }
}

fn append_input_record_types(text: &mut String, records: &BTreeSet<InputRecord>) {
  append_descriptor_types(text, records);
  append_spatial_request_types(text, records);
  append_task_request_types(text, records);
  if records.contains(&InputRecord::RenderRecordParameters) {
    text.push_str(
      "type RenderRecordParameters = {\n  renderKey: number; entity: Entity | null;\n  position: Vector3; direction: Vector3; up: Vector3; size: Vector3;\n  color: readonly [red: number, green: number, blue: number, alpha: number];\n  float6c: number; float70: number; flag74: boolean; flag75: boolean; flag76: boolean; flag77: boolean;\n  byte79: number; byte7a: number;\n};\n",
    );
  }
  if records.contains(&InputRecord::ObjectComponentSpatialDescriptor) {
    text.push_str(
      "type ObjectComponentSpatialDescriptor = {\n  mode: number; configKey: number; anchor: Entity | null; position: Vector3;\n  secondaryEntity: Entity | null; float38: number; float4c: number; float50: number; float54: number; vector58: Vector3;\n};\n",
    );
  }
  if records.contains(&InputRecord::PhysicalAttachmentParameters) {
    text.push_str(
      "type PhysicalAttachmentParameters = {\n  parent: Entity | null; parentOffset: Vector3; rotation: Vector3; entityOffset: Vector3;\n  parentBone: number; rotationOrder: 0 | 1 | 2 | 3 | 4 | 5; entityBone: number;\n  float54: number; word58: number; word5c: number;\n};\n",
    );
  }
  if records.contains(&InputRecord::SpecialAbilityParameters) {
    text.push_str("type SpecialAbilityParameters = { float0: number; float4: number; float8: number };\n");
  }
  if records.contains(&InputRecord::TransportEntryParameters) {
    text.push_str(
      "type TransportEntryParameters = {\n  text: readonly [string | null, string | null, string | null];\n  ped: Ped; vehicle: Vehicle; target: Entity | null;\n  targetBone: number; targetOption: number; targetOffset: Vector3; fallbackPosition: Vector3;\n  speed: number; entryFlags: number; seatIndex: number; timeoutMs: number;\n};\n",
    );
  }
  append_scoped_query_types(text, records);
  if records.contains(&InputRecord::ScopedRecordOptions) || records.contains(&InputRecord::ScopedRecordQueryParameters)
  {
    text.push_str(
      "type ScopedRecordTarget =\n  | { kind: 'fraction' | 'distance'; value: number; origin: number }\n  | { kind: 'marker'; key: number; variant: 1 | 2; origin: number };\n\
       type ScopedRecordOptions =\n  | { kind: 'clear' }\n  | { kind: 'set'; target: ScopedRecordTarget }\n  | { kind: 'moveTowards'; target: ScopedRecordTarget; rate: number }\n  | { kind: 'offsetRate'; rate: number }\n  | { kind: 'mode4'; float24: number; float28: number };\n",
    );
  }
}

fn append_scoped_query_types(text: &mut String, records: &BTreeSet<InputRecord>) {
  if records.contains(&InputRecord::ScopedRecordQueryParameters) {
    text.push_str(
      "type ScopedQueryScalar = { kind: 'boolean'; value: boolean } | { kind: 'number'; value: number };\n\
       type ScopedQueryFilterDetail = { vector: Vector3; option4d: boolean | null; option4f: boolean | null; byte50: number; byte54: number };\n\
       type ScopedQueryFilter = { flags: number; float30: number | null; float38: number | null; detail: ScopedQueryFilterDetail | null; options: ScopedRecordOptions };\n\
       type ScopedQueryTransform =\n  | { kind: 'position'; position: Vector3; vectorC0: Vector3 }\n  | { kind: 'entity'; entity: Entity; boneKey: number | null; position: Vector3; vectorC0: Vector3; mode: number };\n\
       type ScopedRecordQueryParameters = { scalar: ScopedQueryScalar | null; target: ScopedRecordTarget | null; filter: ScopedQueryFilter; transform: ScopedQueryTransform | null };\n",
    );
  }
}

fn append_descriptor_types(text: &mut String, records: &BTreeSet<InputRecord>) {
  let linked = records.contains(&InputRecord::LinkedEntriesDescriptor);
  let queued = records.contains(&InputRecord::DescriptorQueueRequest);
  if linked || queued {
    text.push_str("type DescriptorIdentity = { guid: Guid128 | null; registryId: number };\n");
  }
  if linked {
    text.push_str("type LinkedEntriesDescriptor = { descriptor: DescriptorIdentity; linkedKey: number };\n");
  }
  if records.contains(&InputRecord::TrackedLookupRecord) {
    text.push_str("type TrackedLookupRecord = { key: number; position: Vector3 };\n");
  }
  if queued {
    text.push_str(
      "type DescriptorQueueRequest = {\n  descriptor: DescriptorIdentity; mode: number; dword24: number;\n  volume: VolumeId | null; dword32: number;\n  flags: readonly [flag36: boolean, flag37: boolean, flag38: boolean, flag39: boolean];\n};\n",
    );
  }
  if records.contains(&InputRecord::TaskSlotTarget) {
    text.push_str(
      "type TaskSlotTarget = { mode: 0 } | { mode: 1; entity: Entity } | { mode: 2 | 3; position: Vector3 };\n",
    );
  }
}

fn append_spatial_request_types(text: &mut String, records: &BTreeSet<InputRecord>) {
  let volume = records.contains(&InputRecord::VolumeLockRequest);
  if records.contains(&InputRecord::EntityOrPositionSpatialRequest) {
    text.push_str("type EntityOrPositionSpatialRequest = {\n  entity: Entity | null; position: Vector3; durationSeconds: number;\n  radiusPreset: number; radius: number; byte40: number; byte48: number;\n};\n");
  }
  if volume || records.contains(&InputRecord::SpatialCollectionRequest) {
    text.push_str("type SpatialCollectionRequest = {\n  position: Vector3; entity: Entity | null; radius: number; flags: number;\n  groupKeys: readonly number[]; overrideKeys: readonly number[];\n};\n");
  }
  if volume {
    text.push_str(
      "type VolumeLockRequest = { collection: SpatialCollectionRequest; dword48: number; dword72: number };\n",
    );
  }
}

fn append_task_request_types(text: &mut String, records: &BTreeSet<InputRecord>) {
  if records.contains(&InputRecord::MeleeTaskParameters) {
    text.push_str(
      "type MeleeTaskParameters = {\n  actor: Ped; target: Entity | null; mode: number; byte33: number; byte34: number;\n  profileKey: number; dword40: number; flags: number;\n  fields: readonly [dword44: number, dword48: number, dword52: number, dword56: number, dword60: number];\n};\n",
    );
  }
  if records.contains(&InputRecord::IkPointAtParameters) {
    text.push_str(
      "type IkPointAtParameters = {\n  mode: number; targetPosition: Vector3; target: Entity | null;\n  dword48: number; dword52: number; dword56: number; byte60: number; byte64: number; dword68: number; dword72: number;\n};\n",
    );
  }
}

/// `GET_ENTITY_COORDS` is `natives.getEntityCoords`.
pub fn name(native: &NativeInfo) -> String {
  bridge::camel_case(native.name)
}

/// The other names the command has on `natives`: `PLAYER_PED_ID` is `natives.playerPedId`.
pub fn aliases(native: &NativeInfo) -> Vec<String> {
  native.aliases.iter().map(|alias| bridge::camel_case(alias)).collect()
}

/// A parameter by the name the prototypes give it, moved off a word TypeScript keeps for itself.
pub fn parameter_name(name: &str) -> String {
  if RESERVED.contains(&name) {
    format!("{name}_")
  } else {
    name.to_owned()
  }
}

/// `inventoryId` is `InventoryId`. `object` is not `Object`, which is JavaScript's own.
fn type_name(ty: &str) -> String {
  if ty == "object" {
    return "GameObject".to_owned();
  }
  let mut characters = ty.chars();
  characters
    .next()
    .map(|first| first.to_ascii_uppercase())
    .into_iter()
    .chain(characters)
    .collect()
}

fn managed_output_type(output: ManagedOutput) -> String {
  match output {
    ManagedOutput::FactionTrace => "FactionTraceInfo | null",
    ManagedOutput::CombatContext => "CombatContextData | null",
    ManagedOutput::VariantRegistry => "VariantRegistryArrays | null",
    ManagedOutput::OutfitCounts => "OutfitCollectionCounts",
  }
  .to_owned()
}

/// `(entity: Entity | null, alive: boolean): Vector3`. `None` for a command that takes a raw pointer, which a
/// script cannot call.
pub fn signature(native: &NativeInfo) -> Option<String> {
  let mut taken = Vec::new();
  let mut written = Vec::new();
  for parameter in native.params {
    let maybe = |ty: String| {
      if parameter.nullable && !ty.ends_with("| null") {
        format!("{ty} | null")
      } else {
        ty
      }
    };
    match parameter.param {
      Param::Value(kind) => taken.push((parameter.name, maybe(taken_type(kind)), !parameter.nullable)),
      Param::Text => taken.push((parameter.name, maybe("string".to_owned()), !parameter.nullable)),
      Param::InputRecord(record) => taken.push((parameter.name, format!("{record:?}"), true)),
      Param::ShapeTestEntityList => taken.push((parameter.name, "readonly Entity[]".to_owned(), true)),
      Param::EntityReference => taken.push((parameter.name, "Entity | null".to_owned(), true)),
      Param::PackedHash32Array => taken.push((parameter.name, "readonly (number | bigint)[]".to_owned(), true)),
      Param::SpecialAbilitySlot | Param::ScopedRecordSlot => taken.push((parameter.name, "0 | 1".to_owned(), true)),
      Param::ByteBufferOut { .. } => written.push("Uint8Array".to_owned()),
      Param::Managed { output, access } => {
        if access == Access::InOut {
          taken.push((
            parameter.name,
            "OutfitItemCounters | null | undefined".to_owned(),
            false,
          ));
        }
        written.push(managed_output_type(output));
      }
      Param::Pointer if parameter.nullable => taken.push((parameter.name, "null".to_owned(), false)),
      Param::Pointer => return None,
      kind if kind.managed_output().is_some() => written.push(managed_output_type(ManagedOutput::FactionTrace)),
      Param::Reference { pointee, access, .. } => {
        if access != Access::Out {
          let ty = taken_type(pointee);
          let required = bridge::requires_reference_input(pointee) && (access == Access::InOut || !parameter.nullable);
          let ty = if required || ty.ends_with("| null") {
            ty
          } else {
            format!("{ty} | null")
          };
          taken.push((parameter.name, ty, required));
        }
        if access != Access::In {
          written.push(given_type(pointee));
        }
      }
    }
  }
  // An argument may be left out only when none that must be there comes after it.
  let required = taken
    .iter()
    .rposition(|(_, _, required)| *required)
    .map_or(0, |last| last + 1);
  let params: Vec<String> = taken
    .iter()
    .enumerate()
    .map(|(index, (name, ty, _))| {
      format!(
        "{}{}: {ty}",
        parameter_name(name),
        if index < required { "" } else { "?" }
      )
    })
    .collect();

  // The result, then what the command writes through references: one value as it is, several as an array.
  let mut given: Vec<String> = native.ret.map(given_type).into_iter().chain(written).collect();
  let gives = match given.len() {
    0 => "void".to_owned(),
    1 => given.remove(0),
    _ => format!("[{}]", given.join(", ")),
  };
  Some(format!("({}): {gives}", params.join(", ")))
}

fn given_type(kind: Value) -> String {
  match kind {
    Value::Bool => "boolean".to_owned(),
    Value::Int { bits: 64, .. } | Value::Hash { wide: true } | Value::Raw => "bigint".to_owned(),
    Value::Int { .. } | Value::Float | Value::Hash { wide: false } => "number".to_owned(),
    Value::Vector2 => "Vector2".to_owned(),
    Value::Vector3 => "Vector3".to_owned(),
    Value::Vector4 => "Vector4".to_owned(),
    Value::KeyedRecordState => "KeyedRecordState".to_owned(),
    Value::ScopedPlacement => "ScopedPlacement".to_owned(),
    Value::VolumeComponent30Data => "VolumeComponent30Data".to_owned(),
    Value::PedInteractionTask => "PedInteractionTask".to_owned(),
    Value::InteractionTargetState => "InteractionTargetState".to_owned(),
    Value::KeyedRecordData => "KeyedRecordData".to_owned(),
    Value::KeyCodeInfo => "KeyCodeInfo".to_owned(),
    Value::ScopedRecordQueryResult => "ScopedRecordQueryResult".to_owned(),
    Value::TaggedParameterRecord => "TaggedParameterResult".to_owned(),
    Value::ScriptContextSlotFlags => "ScriptContextSlotFlags".to_owned(),
    Value::UiQueueMessage => "UiQueueMessage".to_owned(),
    Value::SharedState24 => "SharedState24".to_owned(),
    Value::SpatialContextPositions => "SpatialContextPositions".to_owned(),
    Value::CameraStateRecord => "CameraStateRecord".to_owned(),
    Value::SkyCameraSwitchParameters => "SkyCameraSwitchParameters".to_owned(),
    Value::EventStartData => "EventStartData".to_owned(),
    Value::WorldSample => "WorldSample".to_owned(),
    Value::ItemInteractionStartParameters => "ItemInteractionStartParameters".to_owned(),
    Value::Dwords { name, .. } => type_name(name),
    Value::Opaque { name, cells: 2.. } => format!("{} | null", type_name(name)),
    Value::Opaque { name, .. } => type_name(name),
  }
}

/// A script may pass a little more than it gets back: either kind of number where the game wants a whole one.
fn taken_type(kind: Value) -> String {
  match kind {
    Value::Hash { wide: false } => "number | bigint".to_owned(),
    Value::TaggedParameterRecord => "TaggedParameterKind".to_owned(),
    Value::Int { bits: 64, .. } | Value::Hash { wide: true } | Value::Raw => "bigint | number".to_owned(),
    _ => given_type(kind),
  }
}
