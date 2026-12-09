//! The signature of every wrapper as data, for a host that passes values it only knows at run time.

use super::function::{Passed, Wrapper};
use crate::kind::{Param, Plain, Ret};

fn value(plain: Plain) -> String {
  match plain {
    Plain::Bool => "V::Bool".to_owned(),
    Plain::Int { bits, signed } => format!("V::Int {{ bits: {bits}, signed: {signed} }}"),
    Plain::Float => "V::Float".to_owned(),
    Plain::Hash { wide } => format!("V::Hash {{ wide: {wide} }}"),
    Plain::Raw => "V::Raw".to_owned(),
    Plain::Vector2 => "V::Vector2".to_owned(),
    Plain::Vector3 => "V::Vector3".to_owned(),
    Plain::Vector4 => "V::Vector4".to_owned(),
    Plain::KeyedRecordState => "V::KeyedRecordState".to_owned(),
    Plain::ScopedPlacement => "V::ScopedPlacement".to_owned(),
    Plain::VolumeComponent30Data => "V::VolumeComponent30Data".to_owned(),
    Plain::PedInteractionTask => "V::PedInteractionTask".to_owned(),
    Plain::CancellationToken => "V::CancellationToken".to_owned(),
    Plain::InteractionTargetState => "V::InteractionTargetState".to_owned(),
    Plain::KeyedRecordData => "V::KeyedRecordData".to_owned(),
    Plain::KeyCodeInfo => "V::KeyCodeInfo".to_owned(),
    Plain::ScopedRecordQueryResult => "V::ScopedRecordQueryResult".to_owned(),
    Plain::TaggedParameterRecord => "V::TaggedParameterRecord".to_owned(),
    Plain::ScriptContextSlotFlags => "V::ScriptContextSlotFlags".to_owned(),
    Plain::UiQueueMessage => "V::UiQueueMessage".to_owned(),
    Plain::SharedState24 => "V::SharedState24".to_owned(),
    Plain::SpatialContextPositions => "V::SpatialContextPositions".to_owned(),
    Plain::CameraStateRecord => "V::CameraStateRecord".to_owned(),
    Plain::SkyCameraSwitchParameters => "V::SkyCameraSwitchParameters".to_owned(),
    Plain::EventStartData => "V::EventStartData".to_owned(),
    Plain::WorldSample => "V::WorldSample".to_owned(),
    Plain::EmergentEntryData => "V::EmergentEntryData".to_owned(),
    Plain::ItemInteractionStartParameters => "V::ItemInteractionStartParameters".to_owned(),
    Plain::Dwords { name, count } => format!("V::Dwords {{ name: \"{name}\", count: {count} }}"),
    Plain::Opaque { name, cells } => format!("V::Opaque {{ name: \"{name}\", cells: {cells} }}"),
  }
}

fn parameter(passed: &Passed) -> String {
  let param = match passed.param {
    Param::Plain(plain) => format!("P::Value({})", value(plain)),
    Param::Text => "P::Text".to_owned(),
    Param::InputRecord(record) => format!("P::InputRecord(R::{record:?})"),
    Param::ShapeTestEntityList => "P::ShapeTestEntityList".to_owned(),
    Param::EntityReference => "P::EntityReference".to_owned(),
    Param::PackedHash32Array => "P::PackedHash32Array".to_owned(),
    Param::SpecialAbilitySlot => "P::SpecialAbilitySlot".to_owned(),
    Param::ScopedRecordSlot => "P::ScopedRecordSlot".to_owned(),
    Param::NetworkEntryIndex => "P::NetworkEntryIndex".to_owned(),
    Param::AnimationData => "P::AnimationData".to_owned(),
    Param::GpsRequest => "P::GpsRequest".to_owned(),
    Param::ByteBufferOut { length_parameter } => format!("P::ByteBufferOut {{ length_parameter: {length_parameter} }}"),
    Param::ManagedOut(record) => format!(
      "P::Managed {{ output: crate::signature::ManagedOutput::{record:?}, access: A::{:?} }}",
      record.access()
    ),
    Param::Pointer { .. } => "P::Pointer".to_owned(),
    Param::Reference { pointee, bytes, access } => format!(
      "P::Reference {{ pointee: {}, bytes: {bytes}, access: A::{access:?} }}",
      value(pointee)
    ),
  };
  let made = if passed.nullable { "nullable" } else { "new" };
  format!("X::{made}(\"{}\", {param})", passed.label)
}

pub fn row(wrapper: &Wrapper) -> String {
  let params: Vec<String> = wrapper.params.iter().map(parameter).collect();
  let ret = match wrapper.ret {
    Ret::Void => "None".to_owned(),
    Ret::Plain(plain) => format!("Some({})", value(plain)),
  };
  let task = match wrapper.task {
    Some(task) => format!("Some(K::{})", task.variant()),
    None => "None".to_owned(),
  };
  format!(
    "  crate::NativeInfo {{ name: \"{}\", aliases: &{:?}, hash: 0x{:016X}, confidence: {:?}, comment: {:?}, params: \
     &[{}], ret: {ret}, task: {task} }},\n",
    wrapper.command,
    wrapper.aliases,
    wrapper.hash,
    wrapper.confidence,
    wrapper.comment,
    params.join(", "),
  )
}
