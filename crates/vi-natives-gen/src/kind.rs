mod managed;

use std::fmt;

pub use managed::ManagedRecord;

use crate::{
  layout::{Layout, Layouts},
  prototypes::{Direction, Parameter},
};

/// Whole numbers scripts count with, though the prototypes give each a name of its own.
const NUMBERS: [&str; 5] = [
  "entityType",
  "playerIndex",
  "spatialRegionEntryIndex",
  "spatialRegionIndex",
  "typeIndex",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plain {
  Bool,
  Int {
    bits: u32,
    signed: bool,
  },
  Float,
  Hash {
    wide: bool,
  },
  Raw,
  Vector2,
  Vector3,
  Vector4,
  KeyedRecordState,
  ScopedPlacement,
  VolumeComponent30Data,
  PedInteractionTask,
  /// The token an async command takes, which the wrappers have a type of their own for.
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
  Dwords {
    name: &'static str,
    count: u32,
  },
  /// A value the wrappers only carry: `name` is the type in the prototypes.
  Opaque {
    name: &'static str,
    cells: u32,
  },
}

impl Plain {
  pub fn cells(self) -> u32 {
    match self {
      Plain::Vector3 | Plain::Vector4 | Plain::KeyedRecordState | Plain::ScopedRecordQueryResult => 2,
      Plain::ScopedPlacement | Plain::VolumeComponent30Data | Plain::KeyCodeInfo => 6,
      Plain::TaggedParameterRecord => 25,
      Plain::PedInteractionTask => 5,
      Plain::InteractionTargetState
      | Plain::SkyCameraSwitchParameters
      | Plain::EmergentEntryData
      | Plain::ScriptContextSlotFlags => 8,
      Plain::ItemInteractionStartParameters => 9,
      Plain::KeyedRecordData | Plain::EventStartData => 7,
      Plain::UiQueueMessage | Plain::SharedState24 => 3,
      Plain::SpatialContextPositions | Plain::CameraStateRecord | Plain::WorldSample => 4,
      Plain::Dwords { count, .. } => count.div_ceil(2),
      Plain::Opaque { cells, .. } => cells,
      _ => 1,
    }
  }

  fn output_only(self) -> bool {
    matches!(
      self,
      Plain::ScopedPlacement
        | Plain::VolumeComponent30Data
        | Plain::PedInteractionTask
        | Plain::InteractionTargetState
        | Plain::KeyedRecordData
        | Plain::KeyCodeInfo
        | Plain::ScopedRecordQueryResult
        | Plain::UiQueueMessage
        | Plain::SharedState24
        | Plain::WorldSample
        | Plain::EmergentEntryData
    )
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
  In,
  Out,
  InOut,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

impl InputRecord {
  fn bytes(self) -> u32 {
    match self {
      Self::InteractionActionSettings | Self::VehicleManagementEventData => 24,
      Self::UiStateEventData | Self::TrackedLookupRecord => 32,
      Self::LinkedEntriesDescriptor | Self::DescriptorQueueRequest => 40,
      Self::TaskSlotTarget => 48,
      Self::EntityOrPositionSpatialRequest => 49,
      Self::MeleeTaskParameters => 68,
      Self::SpatialCollectionRequest => 72,
      Self::VolumeLockRequest | Self::IkPointAtParameters => 76,
      Self::SpatialRecordQuery => 192,
      Self::RenderRecordParameters => 128,
      Self::PhysicalAttachmentParameters => 96,
      Self::ObjectComponentSpatialDescriptor => 104,
      Self::ScopedRecordQueryParameters => 224,
      Self::SpecialAbilityParameters => 12,
      Self::TransportEntryParameters => 160,
      Self::ScopedRecordOptions => 33,
    }
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Param {
  Plain(Plain),
  /// A VM string, built from the caller's text.
  Text,
  InputRecord(InputRecord),
  EntityReference,
  PackedHash32Array,
  ShapeTestEntityList,
  SpecialAbilitySlot,
  ScopedRecordSlot,
  NetworkEntryIndex,
  AnimationData,
  GpsRequest,
  ManagedOut(ManagedRecord),
  ByteBufferOut {
    length_parameter: usize,
  },
  /// An address the generator cannot give storage for: raw data, or a reference whose size is not known.
  Pointer {
    constant: bool,
  },
  /// The address of `bytes` bytes holding a value of the pointee's kind.
  Reference {
    pointee: Plain,
    bytes: u32,
    access: Access,
  },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ret {
  Void,
  Plain(Plain),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Problem {
  /// The type is not in the generator's table.
  Unknown,
  /// The table gives the type another size than the generator passes it in.
  Size,
  /// `void` where a value is passed.
  NoValue,
  /// A reference the generator has not been taught to pass: to a vector other than `vector3`.
  Reference,
  /// A reference that may be zero, to a value that is passed through a temporary.
  NullableReference,
  OutputOnly,
  /// A value a command takes and none returns.
  TakenOnly,
  InOutOnly,
  InputRecordReference,
  InputCell,
  BufferLengthParameter,
}

#[derive(Debug, PartialEq, Eq)]
pub struct KindError {
  pub ty: String,
  pub problem: Problem,
}

impl fmt::Display for KindError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let ty = &self.ty;
    match self.problem {
      Problem::Unknown => write!(f, "the generator's table (types.tsv) does not have the type `{ty}`"),
      Problem::Size => write!(f, "the table gives `{ty}` a size the generator does not pass it in"),
      Problem::NoValue => write!(f, "`{ty}` is not a value to pass"),
      Problem::Reference => write!(f, "the generator does not pass a reference to `{ty}`"),
      Problem::NullableReference => write!(f, "the generator does not pass a reference to `{ty}` that may be zero"),
      Problem::OutputOnly => write!(f, "`{ty}` can only be used as an out reference"),
      Problem::TakenOnly => write!(f, "`{ty}` is a value a command takes, and none returns"),
      Problem::InOutOnly => write!(f, "`{ty}` requires a non-null inout reference"),
      Problem::InputRecordReference => write!(f, "`{ty}` requires a non-null input reference"),
      Problem::InputCell => write!(f, "`{ty}` requires a non-null input cell"),
      Problem::BufferLengthParameter => write!(
        f,
        "a sized output buffer needs a non-null 32-bit integer length parameter"
      ),
    }
  }
}

impl std::error::Error for KindError {}

enum Shape {
  Void,
  Plain(Plain),
  Text,
  InputRecord(InputRecord),
  EntityReference,
  InputCell(Param),
  ManagedOut(ManagedRecord),
  Address,
}

fn shape(layout: Layout) -> Shape {
  if let Some(count) = layout.dwords {
    return Shape::Plain(Plain::Dwords {
      name: layout.name,
      count,
    });
  }
  if let Some(record) = ManagedRecord::from_name(layout.name) {
    return Shape::ManagedOut(record);
  }
  if let Some(parameter) = input_cell(layout.name) {
    return Shape::InputCell(parameter);
  }
  let int = |bits, signed| Shape::Plain(Plain::Int { bits, signed });
  match layout.name {
    "void" => Shape::Void,
    "vmString" => Shape::Text,
    "cString" | "nativeDataPointer" => Shape::Address,
    "bool" | "bool32" => Shape::Plain(Plain::Bool),
    "int8" => int(8, true),
    "int16" => int(16, true),
    "int32" => int(32, true),
    "int64" => int(64, true),
    "uint8" => int(8, false),
    "uint16" => int(16, false),
    "uint32" => int(32, false),
    "uint64" => int(64, false),
    "float32" => Shape::Plain(Plain::Float),
    "hash32" => Shape::Plain(Plain::Hash { wide: false }),
    "hash64" => Shape::Plain(Plain::Hash { wide: true }),
    "cell" => Shape::Plain(Plain::Raw),
    "vector2" => Shape::Plain(Plain::Vector2),
    "vector3" => Shape::Plain(Plain::Vector3),
    "vector4" | "quaternion" => Shape::Plain(Plain::Vector4),
    "keyedRecordState" => Shape::Plain(Plain::KeyedRecordState),
    "scopedPlacement" => Shape::Plain(Plain::ScopedPlacement),
    "volumeComponent30Data" => Shape::Plain(Plain::VolumeComponent30Data),
    "pedInteractionTask" => Shape::Plain(Plain::PedInteractionTask),
    "managedCancellationToken" => Shape::Plain(Plain::CancellationToken),
    "interactionTargetState" => Shape::Plain(Plain::InteractionTargetState),
    "keyedRecordData" => Shape::Plain(Plain::KeyedRecordData),
    "keyCodeInfo" => Shape::Plain(Plain::KeyCodeInfo),
    "scopedRecordQueryResult" => Shape::Plain(Plain::ScopedRecordQueryResult),
    "taggedParameterRecord" => Shape::Plain(Plain::TaggedParameterRecord),
    "scriptContextSlotFlags" => Shape::Plain(Plain::ScriptContextSlotFlags),
    "uiQueueMessage" => Shape::Plain(Plain::UiQueueMessage),
    "sharedState24" => Shape::Plain(Plain::SharedState24),
    "spatialContextPositions" => Shape::Plain(Plain::SpatialContextPositions),
    "cameraStateRecord" => Shape::Plain(Plain::CameraStateRecord),
    "skyCameraSwitchParameters" => Shape::Plain(Plain::SkyCameraSwitchParameters),
    "eventStartData" => Shape::Plain(Plain::EventStartData),
    "worldSample" => Shape::Plain(Plain::WorldSample),
    "emergentEntryData" => Shape::Plain(Plain::EmergentEntryData),
    "interactionActionSettings" => Shape::InputRecord(InputRecord::InteractionActionSettings),
    "vehicleManagementEventData" => Shape::InputRecord(InputRecord::VehicleManagementEventData),
    "uiStateEventData" => Shape::InputRecord(InputRecord::UiStateEventData),
    "linkedEntriesDescriptor" => Shape::InputRecord(InputRecord::LinkedEntriesDescriptor),
    "descriptorQueueRequest" => Shape::InputRecord(InputRecord::DescriptorQueueRequest),
    "taskSlotTarget" => Shape::InputRecord(InputRecord::TaskSlotTarget),
    "entityOrPositionSpatialRequest" => Shape::InputRecord(InputRecord::EntityOrPositionSpatialRequest),
    "spatialCollectionRequest" => Shape::InputRecord(InputRecord::SpatialCollectionRequest),
    "volumeLockRequest" => Shape::InputRecord(InputRecord::VolumeLockRequest),
    "spatialRecordQuery" => Shape::InputRecord(InputRecord::SpatialRecordQuery),
    "meleeTaskParameters" => Shape::InputRecord(InputRecord::MeleeTaskParameters),
    "ikPointAtParameters" => Shape::InputRecord(InputRecord::IkPointAtParameters),
    "trackedLookupRecord" => Shape::InputRecord(InputRecord::TrackedLookupRecord),
    "engineEntityReference" => Shape::EntityReference,
    "renderRecordParameters" => Shape::InputRecord(InputRecord::RenderRecordParameters),
    "physicalAttachmentParameters" => Shape::InputRecord(InputRecord::PhysicalAttachmentParameters),
    "objectComponentSpatialDescriptor" => Shape::InputRecord(InputRecord::ObjectComponentSpatialDescriptor),
    "scopedRecordQueryParameters" => Shape::InputRecord(InputRecord::ScopedRecordQueryParameters),
    "specialAbilityParameters" => Shape::InputRecord(InputRecord::SpecialAbilityParameters),
    "transportEntryParameters" => Shape::InputRecord(InputRecord::TransportEntryParameters),
    "itemInteractionStartParameters" => Shape::Plain(Plain::ItemInteractionStartParameters),
    "scopedRecordOptions" => Shape::InputRecord(InputRecord::ScopedRecordOptions),
    name if NUMBERS.contains(&name) => int(32, true),
    name => Shape::Plain(Plain::Opaque {
      name,
      cells: layout.cells,
    }),
  }
}

fn input_cell(name: &str) -> Option<Param> {
  match name {
    "specialAbilitySlot" => Some(Param::SpecialAbilitySlot),
    "shapeTestEntityList" => Some(Param::ShapeTestEntityList),
    "packedHash32Array" => Some(Param::PackedHash32Array),
    "scopedRecordSlot" => Some(Param::ScopedRecordSlot),
    "networkEntryIndex" => Some(Param::NetworkEntryIndex),
    "animationData" => Some(Param::AnimationData),
    "gpsRequest" => Some(Param::GpsRequest),
    _ => None,
  }
}

fn known(layouts: &Layouts, ty: &str) -> Result<(Layout, Shape), KindError> {
  let fail = |problem| KindError {
    ty: ty.to_owned(),
    problem,
  };
  let layout = layouts.get(ty).ok_or_else(|| fail(Problem::Unknown))?;
  let shape = shape(layout);
  let cells = match shape {
    Shape::Void => 0,
    Shape::Plain(plain) => plain.cells(),
    Shape::Text | Shape::Address | Shape::InputCell(_) | Shape::EntityReference => 1,
    Shape::InputRecord(record) => record.bytes().div_ceil(8),
    Shape::ManagedOut(record) => record.bytes() / 8,
  };
  let valid_bytes = match shape {
    Shape::InputRecord(record) => layout.reference_bytes == Some(record.bytes()),
    Shape::ManagedOut(record) => layout.reference_bytes == Some(record.bytes()),
    Shape::EntityReference => layout.reference_bytes == Some(8),
    Shape::InputCell(Param::ShapeTestEntityList | Param::PackedHash32Array) => layout.reference_bytes.is_none(),
    Shape::InputCell(Param::SpecialAbilitySlot | Param::ScopedRecordSlot) => layout.reference_bytes == Some(4),
    Shape::InputCell(Param::NetworkEntryIndex) => layout.reference_bytes == Some(2),
    Shape::InputCell(Param::AnimationData) => layout.managed_payload_bytes == Some(144),
    Shape::InputCell(Param::GpsRequest) => layout.managed_payload_bytes == Some(48),
    Shape::Plain(Plain::Opaque {
      name: "managedAnimationCommandSource",
      ..
    }) => layout.managed_payload_bytes == Some(240),
    Shape::Plain(Plain::Opaque {
      name: "managedAnimationCommand",
      ..
    }) => layout.managed_payload_bytes == Some(16),
    _ => layout.managed_payload_bytes.is_none(),
  };
  if cells == layout.cells && valid_bytes {
    Ok((layout, shape))
  } else {
    Err(fail(Problem::Size))
  }
}

/// The bytes behind a reference to a value the wrappers have a type of exactly that size for, or pass through a
/// temporary of it.
fn pointee_bytes(pointee: Plain) -> Option<&'static [u32]> {
  match pointee {
    Plain::Bool => Some(&[1, 4]),
    Plain::Int { bits: 8, .. } => Some(&[1]),
    Plain::Int { bits: 16, .. } => Some(&[2]),
    Plain::Int { bits: 64, .. } | Plain::Hash { wide: true } => Some(&[8]),
    Plain::Int { .. } | Plain::Float | Plain::Hash { wide: false } => Some(&[4]),
    Plain::Vector3 => Some(&[16]),
    Plain::KeyedRecordState | Plain::ScopedRecordQueryResult => Some(&[12]),
    Plain::TaggedParameterRecord => Some(&[200]),
    Plain::ScopedPlacement | Plain::KeyCodeInfo => Some(&[48]),
    Plain::VolumeComponent30Data => Some(&[46]),
    Plain::PedInteractionTask => Some(&[40]),
    Plain::InteractionTargetState | Plain::SkyCameraSwitchParameters | Plain::ScriptContextSlotFlags => Some(&[64]),
    Plain::KeyedRecordData | Plain::EventStartData => Some(&[52]),
    Plain::WorldSample => Some(&[28]),
    Plain::EmergentEntryData => Some(&[64]),
    Plain::ItemInteractionStartParameters => Some(&[67]),
    Plain::UiQueueMessage | Plain::SharedState24 => Some(&[24]),
    Plain::SpatialContextPositions | Plain::CameraStateRecord => Some(&[32]),
    Plain::Raw
    | Plain::Vector2
    | Plain::Vector4
    | Plain::Dwords { .. }
    | Plain::CancellationToken
    | Plain::Opaque { .. } => None,
  }
}

fn reference(
  ty: &str,
  layout: Layout,
  shape: &Shape,
  direction: Direction,
  nullable: bool,
) -> Result<Param, KindError> {
  let fail = |problem| KindError {
    ty: ty.to_owned(),
    problem,
  };
  let access = match direction {
    Direction::In => Access::In,
    Direction::Out => Access::Out,
    Direction::InOut => Access::InOut,
  };
  let (&Shape::Plain(pointee), Some(bytes)) = (shape, layout.reference_bytes) else {
    return Ok(Param::Pointer {
      constant: access == Access::In,
    });
  };
  match pointee {
    Plain::Opaque { .. } | Plain::Dwords { .. } => {}
    Plain::Vector2 | Plain::Vector4 | Plain::Raw | Plain::CancellationToken => {
      return Err(fail(Problem::Reference));
    }
    _ if !pointee_bytes(pointee).is_some_and(|sizes| sizes.contains(&bytes)) => return Err(fail(Problem::Size)),
    Plain::Bool if nullable => return Err(fail(Problem::NullableReference)),
    _ => {}
  }
  Ok(Param::Reference { pointee, bytes, access })
}

fn sized_output_buffer(parameter: &Parameter, parameters: &[Parameter], length: &str) -> Result<Param, KindError> {
  let ty = parameter.ty.as_str();
  let index = parameters.iter().position(|candidate| {
    candidate.name == length
      && matches!(candidate.ty.as_str(), "int32" | "uint32")
      && candidate.direction.is_none()
      && !candidate.nullable
  });
  match index {
    Some(length_parameter)
      if ty == "nativeDataPointer" && parameter.direction == Some(Direction::Out) && !parameter.nullable =>
    {
      Ok(Param::ByteBufferOut { length_parameter })
    }
    _ => Err(KindError {
      ty: ty.to_owned(),
      problem: Problem::BufferLengthParameter,
    }),
  }
}

fn managed_output(record: ManagedRecord, parameter: &Parameter) -> Result<Param, KindError> {
  let (direction, problem) = match record.access() {
    Access::InOut => (Direction::InOut, Problem::InOutOnly),
    Access::In | Access::Out => (Direction::Out, Problem::OutputOnly),
  };
  if parameter.direction == Some(direction) && !parameter.nullable && parameter.byte_length_parameter.is_none() {
    Ok(Param::ManagedOut(record))
  } else {
    Err(KindError {
      ty: parameter.ty.clone(),
      problem,
    })
  }
}

pub fn param(layouts: &Layouts, parameter: &Parameter, parameters: &[Parameter]) -> Result<Param, KindError> {
  let ty = parameter.ty.as_str();
  let (layout, shape) = known(layouts, ty)?;
  if let Shape::ManagedOut(record) = shape {
    return managed_output(record, parameter);
  }
  if let Shape::InputCell(kind) = shape {
    return if parameter.direction.is_none() && parameter.byte_length_parameter.is_none() && !parameter.nullable {
      Ok(kind)
    } else {
      Err(KindError {
        ty: ty.to_owned(),
        problem: Problem::InputCell,
      })
    };
  }
  if let Some(length) = &parameter.byte_length_parameter {
    return sized_output_buffer(parameter, parameters, length);
  }
  if matches!(shape, Shape::Plain(plain) if plain.output_only()) && parameter.direction != Some(Direction::Out) {
    return Err(KindError {
      ty: ty.to_owned(),
      problem: Problem::OutputOnly,
    });
  }
  if matches!(
    shape,
    Shape::Plain(Plain::ScriptContextSlotFlags | Plain::TaggedParameterRecord)
  ) && (parameter.direction != Some(Direction::InOut) || parameter.nullable)
  {
    return Err(KindError {
      ty: ty.to_owned(),
      problem: Problem::InOutOnly,
    });
  }
  if let Some(direction) = parameter.direction {
    match shape {
      Shape::InputRecord(record) if direction == Direction::In && !parameter.nullable => {
        return Ok(Param::InputRecord(record));
      }
      Shape::EntityReference if direction == Direction::In && !parameter.nullable => return Ok(Param::EntityReference),
      Shape::InputRecord(_) | Shape::EntityReference => return Err(input_record_reference(ty)),
      _ => {}
    }
    return reference(ty, layout, &shape, direction, parameter.nullable);
  }
  match shape {
    Shape::Plain(plain) => Ok(Param::Plain(plain)),
    Shape::Text => Ok(Param::Text),
    Shape::ManagedOut(_) => Err(KindError {
      ty: ty.to_owned(),
      problem: Problem::OutputOnly,
    }),
    Shape::InputRecord(_) | Shape::EntityReference => Err(input_record_reference(ty)),
    Shape::InputCell(_) => Err(KindError {
      ty: ty.to_owned(),
      problem: Problem::InputCell,
    }),
    Shape::Address => Ok(Param::Pointer {
      constant: ty == "cString",
    }),
    Shape::Void => Err(KindError {
      ty: ty.to_owned(),
      problem: Problem::NoValue,
    }),
  }
}

pub fn ret(layouts: &Layouts, ty: &str) -> Result<Ret, KindError> {
  let problem = match known(layouts, ty)?.1 {
    Shape::Void => return Ok(Ret::Void),
    Shape::Plain(Plain::CancellationToken) => Problem::TakenOnly,
    Shape::ManagedOut(_) => Problem::OutputOnly,
    Shape::Plain(Plain::TaggedParameterRecord) => Problem::InOutOnly,
    Shape::Plain(plain) => return Ok(Ret::Plain(plain)),
    Shape::InputRecord(_) | Shape::EntityReference => return Err(input_record_reference(ty)),
    Shape::InputCell(_) => Problem::InputCell,
    // An address: the wrappers do not read what it points at.
    Shape::Text | Shape::Address => return Ok(Ret::Plain(Plain::Raw)),
  };
  Err(KindError {
    ty: ty.to_owned(),
    problem,
  })
}

fn input_record_reference(ty: &str) -> KindError {
  KindError {
    ty: ty.to_owned(),
    problem: Problem::InputRecordReference,
  }
}

/// The name and the cells of a type the wrappers only carry.
pub fn opaque(layout: Layout) -> Option<(&'static str, u32)> {
  match shape(layout) {
    Shape::Plain(Plain::Opaque { name, cells }) => Some((name, cells)),
    _ => None,
  }
}
