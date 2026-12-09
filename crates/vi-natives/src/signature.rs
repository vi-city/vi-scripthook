//! What a command takes and returns, as data: for a host that passes values it only knows at run time, as a script
//! engine does. It mirrors what the generated wrappers do with the same values.

/// A value passed in cells as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Value {
  Bool,
  /// A whole number of 8, 16, 32 or 64 bits.
  Int {
    bits: u8,
    signed: bool,
  },
  Float,
  Hash {
    wide: bool,
  },
  /// A cell whose meaning the prototypes do not give, or an address the command returns.
  Raw,
  /// Two floats in one cell.
  Vector2,
  /// Two cells.
  Vector3,
  /// Four floats in two cells: a quaternion is one.
  Vector4,
  KeyedRecordState,
  ScopedPlacement,
  VolumeComponent30Data,
  PedInteractionTask,
  /// What an async command takes as its cancellation token: a [`crate::CancellationToken`], one cell. No command
  /// returns one.
  CancellationToken,
  InteractionTargetState,
  KeyedRecordData,
  KeyCodeInfo,
  ScopedRecordQueryResult,
  TaggedParameterRecord,
  ScriptContextSlotFlags,
  UiQueueMessage,
  SharedState24,
  SpatialContextPositions,
  CameraStateRecord,
  SkyCameraSwitchParameters,
  EventStartData,
  WorldSample,
  EmergentEntryData,
  ItemInteractionStartParameters,
  /// A packed sequence of 32-bit fields in byte order.
  Dwords {
    name: &'static str,
    count: u16,
  },
  /// A value that is only carried from one command to another: a handle, an identifier, a record. `name` is its type
  /// in the prototypes (`ped`, `inventoryId`). An entity is one of two cells; all zero names nothing.
  Opaque {
    name: &'static str,
    cells: u8,
  },
}

impl Value {
  pub fn cells(self) -> usize {
    match self {
      Value::Vector3 | Value::Vector4 | Value::KeyedRecordState => 2,
      Value::ScopedPlacement | Value::VolumeComponent30Data | Value::KeyCodeInfo => 6,
      Value::ScriptContextSlotFlags => 8,
      Value::ScopedRecordQueryResult => 2,
      Value::TaggedParameterRecord => 25,
      Value::PedInteractionTask => 5,
      Value::InteractionTargetState | Value::SkyCameraSwitchParameters | Value::EmergentEntryData => 8,
      Value::ItemInteractionStartParameters => 9,
      Value::KeyedRecordData | Value::EventStartData => 7,
      Value::UiQueueMessage | Value::SharedState24 => 3,
      Value::SpatialContextPositions | Value::CameraStateRecord | Value::WorldSample => 4,
      Value::Dwords { count, .. } => usize::from(count).div_ceil(2),
      Value::Opaque { cells, .. } => usize::from(cells),
      _ => 1,
    }
  }

  pub fn reference_alignment(self) -> usize {
    match self {
      Value::Vector3 => align_of::<crate::Vector3>(),
      Value::VolumeComponent30Data => align_of::<crate::VolumeComponent30Data>(),
      Value::InteractionTargetState => align_of::<crate::InteractionTargetState>(),
      Value::SpatialContextPositions => align_of::<crate::SpatialContextPositions>(),
      Value::CameraStateRecord => align_of::<crate::CameraStateRecord>(),
      Value::SkyCameraSwitchParameters => align_of::<crate::SkyCameraSwitchParameters>(),
      Value::WorldSample => align_of::<crate::WorldSample>(),
      Value::EmergentEntryData => align_of::<crate::EmergentEntryData>(),
      Value::TaggedParameterRecord => align_of::<crate::TaggedParameterRecord>(),
      Value::Opaque {
        name: "activityTransitionParameters",
        ..
      } => align_of::<crate::types::ActivityTransitionParameters>(),
      Value::Opaque { name: "guid128", .. } => align_of::<crate::types::Guid128>(),
      _ => align_of::<u64>(),
    }
  }

  /// Offset from the record base to the field requiring `reference_alignment`.
  pub fn reference_alignment_offset(self) -> usize {
    match self {
      Value::WorldSample | Value::TaggedParameterRecord => size_of::<u64>(),
      _ => 0,
    }
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
  /// The command reads the value.
  In,
  /// The command writes it.
  Out,
  InOut,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum InputRecord {
  InteractionActionSettings,
  VehicleManagementEventData,
  UiStateEventData,
  LinkedEntriesDescriptor,
  DescriptorQueueRequest,
  TaskSlotTarget,
  EntityOrPositionSpatialRequest,
  SpatialCollectionRequest,
  VolumeLockRequest,
  SpatialRecordQuery,
  MeleeTaskParameters,
  IkPointAtParameters,
  TrackedLookupRecord,
  RenderRecordParameters,
  PhysicalAttachmentParameters,
  ObjectComponentSpatialDescriptor,
  ScopedRecordQueryParameters,
  SpecialAbilityParameters,
  TransportEntryParameters,
  ScopedRecordOptions,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Param {
  Value(Value),
  /// A cell pointing at a [`crate::VmString`].
  Text,
  /// A read-only record prepared by the host and kept live during the call.
  InputRecord(InputRecord),
  ShapeTestEntityList,
  EntityReference,
  PackedHash32Array,
  SpecialAbilitySlot,
  ScopedRecordSlot,
  NetworkEntryIndex,
  AnimationData,
  GpsRequest,
  Managed {
    output: ManagedOutput,
    access: Access,
  },
  /// A caller-owned byte buffer sized by the named input's position in the native parameter list.
  ByteBufferOut {
    length_parameter: usize,
  },
  /// An address the prototypes give no size for: nothing can be put behind it for the caller.
  Pointer,
  /// A cell pointing at `bytes` bytes that hold a value of the pointee's kind: all of it, or its low bytes.
  Reference {
    pointee: Value,
    bytes: u16,
    access: Access,
  },
}

/// What the task of an async command is of: the kinds vi-decompiler's table of tasks has. Every script of the game
/// passes a command the same type for its task (build 1.0.2.1, 709 calls in the scripts of story mode).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TaskOf {
  /// The VM's own `Task`: no result.
  Nothing,
  Bool,
  Int,
  Ulong,
  /// `ArchetypeHashString`: the 64-bit hash of a model.
  Model,
  /// `RSGS.Core.Players.SwitchResult`, an enum of 32 bits.
  SwitchResult,
  /// `PedMethods+DynamicOutfitHandle`: 4 bytes.
  Outfit,
  /// `PedMethods+CharacterAppearanceHandle`: 12 bytes.
  Appearance,
  Ped,
  Prop,
  Vehicle,
  Entity,
  VehicleRatings,
  WorldEventSelectionResult,
  InitialRespawnData,
}

/// How the result of a task is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskResult {
  Nothing,
  /// A value in the task's own cells, of which the command writes this many bytes: what is past them is not the
  /// value's.
  Value {
    value: Value,
    bytes: u8,
  },
  /// A reference to an object that holds a struct, or null: the task is of a `StructWrapper`.
  Boxed,
}

impl TaskOf {
  /// The bytes are those the commands' handlers write (vi-decompiler's table of tasks, read in IDA), and the
  /// values the prototypes' types for the same things.
  pub fn result(self) -> TaskResult {
    let value = |value, bytes| TaskResult::Value { value, bytes };
    let whole = |bits, signed| Value::Int { bits, signed };
    let carried = |name, bytes| value(Value::Opaque { name, cells: 2 }, bytes);
    match self {
      TaskOf::Nothing => TaskResult::Nothing,
      TaskOf::Bool => value(Value::Bool, 1),
      TaskOf::Int | TaskOf::SwitchResult => value(whole(32, true), 4),
      TaskOf::Ulong => value(whole(64, false), 8),
      TaskOf::Model => value(Value::Hash { wide: true }, 8),
      TaskOf::Outfit => value(whole(32, false), 4),
      TaskOf::Appearance => carried("characterAppearanceHandle", 12),
      TaskOf::Ped => carried("ped", 16),
      TaskOf::Prop => carried("prop", 16),
      TaskOf::Vehicle => carried("vehicle", 16),
      TaskOf::Entity => carried("entity", 16),
      TaskOf::VehicleRatings | TaskOf::WorldEventSelectionResult | TaskOf::InitialRespawnData => TaskResult::Boxed,
    }
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManagedOutput {
  FactionTrace,
  CombatContext,
  VariantRegistry,
  OutfitCounts,
  GamerDetails,
  NetworkRecordDetails,
  NetworkEntryGroupDetails,
}

impl Param {
  pub fn managed_output(self) -> Option<ManagedOutput> {
    match self {
      Self::Managed { output, .. } => Some(output),
      Self::Reference {
        pointee: Value::Opaque {
          name: "managedFactionTraceInfo",
          cells: 1,
        },
        bytes: 8,
        access: Access::Out,
      } => Some(ManagedOutput::FactionTrace),
      _ => None,
    }
  }
}
