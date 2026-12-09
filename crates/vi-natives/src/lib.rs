//! Typed wrappers for the game's native commands, one `unsafe fn` per command of vi-decompiler's native prototypes.
//!
//! A command with a name is that name in snake case (`commands::get_entity_coords`). One known only by its hash is
//! `_0x…`, the hash in small letters (`commands::_0x0207adbaa8be3b91`). An alias of a command, another name it is
//! known by, is a function too (`commands::player_ped_id`), deprecated in favour of the command's own name. A type the
//! prototypes name that the wrappers only carry from one command to another is a type of [`types`] (`types::Ped`,
//! `types::InventoryId`). A type that is another with more known of it turns into that one, and a command that takes
//! the wider type takes it as it is: `commands::get_entity_coords(ped, true)`.
//!
//! Component natives that take an [`EntityReference`] use a resolved script Entity handle. The scripthook
//! registers the game's resolver on the verified build. Other hosts can register a resolver with
//! [`set_entity_resolver`] and call [`EntityReference::resolve`] immediately before the native on the script thread.
//!
//! # Safety
//!
//! Every wrapper has the same contract:
//!
//! - Call it only on a thread of the game that is running a script, as the scripthook's tick is.
//! - Handles passed in must name things that still exist.
//! - The signature is the prototype's, worked out from the game's handler and the scripts that call it. A wrong one
//!   makes the handler read cells that were not passed or write more than was reserved.
//! - Raw pointers must point at what the command expects, for as long as it uses them.
//! - The indexed emergent entry call requires a live table and an index within it. Use [`with_emergent_entry`] to keep
//!   that entry valid through the call.
//! - Spatial record queries with volume filters require valid volume handles. Use [`with_spatial_volumes`] on the
//!   script thread to check their liveness before invoking the generated wrapper.
//! - Keep managed outputs, including the faction trace object and the arrays in a combat context, rooted for the call
//!   and any subsequent read. Combat context commands need a thread whose program has their array element type. The JS
//!   bridge uses the host's managed output scope and copies the fields.

pub mod animation_command;
pub mod animation_component;
mod animation_data;
pub mod animation_record;
mod buffer;
mod cancellation;
mod descriptors;
mod emergent_entry;
mod entity_reference;
mod generated;
mod gps_request;
mod handles;
mod hash32_array;
mod input_records;
mod invoker;
mod native_text;
mod network_group_text;
mod physical_attachment;
mod records;
mod render_record;
pub mod scoped_event;
mod scoped_options;
mod scoped_query;
mod script_context;
pub mod script_field;
pub mod script_table;
mod shape_tests;
pub mod signature;
mod spatial_record_query;
mod spatial_requests;
mod tagged_parameter;
mod task_requests;
mod tasks;
mod text;

pub use animation_data::{
  AnimationData, AnimationDataHost, AnimationObject, set_animation_data_host, with_animation_data,
};
pub use buffer::ByteBufferLengthError;
pub use cancellation::{
  CancellationSource, CancellationToken, MakeSource, Source, SourcesAlreadySet, WeakCancellationSource, set_sources,
};
pub use descriptors::{
  DescriptorIdentity, DescriptorQueueRequest, LinkedEntriesDescriptor, ObjectComponentSpatialDescriptor,
  TaskSlotPositionMode, TaskSlotTarget, TrackedLookupRecord,
};
pub use emergent_entry::{
  EmergentEntryData, EmergentEntryScope, EmergentEntryUnavailable, INDEXED_EMERGENT_ENTRY, set_emergent_entry_scope,
  with_emergent_entry,
};
pub use entity_reference::{
  EntityReference, EntityResolver, EntityResolverAlreadySet, EntityResolverUnavailable, set_entity_resolver,
};
pub use generated::{NATIVES, SUBTYPES, TASK_TYPES, commands, types};
pub use gps_request::{
  APPLY_SCRIPT_CONTEXT_SLOT_PARAMETERS, GpsDestination, GpsRequest, GpsRequestError, GpsRequestHost, GpsRequestRef,
  set_gps_request_host, with_gps_request,
};
pub use handles::Subtype;
pub use hash32_array::{Hash32ArrayError, PackedHash32Array};
pub use input_records::{
  InputRecordCells, InteractionActionSettings, PreparedInputRecord, UiStateEventData, VehicleManagementEventData,
};
pub use invoker::{
  Invoker, InvokerAlreadySet, ManagedOutputScope, invoke, set_invoker, set_managed_output_scope, with_managed_output,
};
pub use native_text::{capture_gamer_name, capture_native_text, with_gamer_name_capture, with_native_text_capture};
pub use network_group_text::{
  NetworkGroupText, capture_network_group_text, with_network_group_items, with_network_group_text,
};
pub use physical_attachment::{AttachmentBone, AttachmentRotationOrder, PhysicalAttachmentParameters};
pub use records::{
  CameraStateRecord, CombatContextData, EventStartData, GamerDetails, InteractionTargetState, KeyCodeInfo,
  KeyedRecordData, KeyedRecordState, NetworkEntryGroupDetails, NetworkRecordDetails, OutfitCollectionCounts,
  PedInteractionTask, ScopedPlacement, SharedState24, SkyCameraSwitchParameters, SpatialContextPositions,
  UiQueueMessage, VariantRegistryArrays, VolumeComponent30Data, WorldSample,
};
pub use render_record::RenderRecordParameters;
pub use scoped_options::{ScopedMarkerVariant, ScopedRecordOptions, ScopedRecordSlot, ScopedRecordTarget};
pub use scoped_query::{
  ScopedQueryFilter, ScopedQueryFilterDetail, ScopedQueryScalar, ScopedQueryTransform, ScopedRecordQueryParameters,
  ScopedRecordQueryResult,
};
pub use script_context::{ScriptContextFlagGroup, ScriptContextSlotFlags};
pub use shape_tests::{ShapeTestEntityList, ShapeTestEntityListError};
pub use spatial_record_query::{
  SUBMIT_SPATIAL_RECORD_QUERY, SpatialRecordQuery, SpatialVolumeError, SpatialVolumePreference,
  SpatialVolumeRequirement, SpatialVolumeScope, set_spatial_volume_scope, with_spatial_volumes,
};
pub use spatial_requests::{EntityOrPositionSpatialRequest, SpatialCollectionRequest, VolumeLockRequest};
pub use tagged_parameter::{TaggedParameterKind, TaggedParameterRecord};
pub use task_requests::{
  IkPointAtParameters, ItemInteractionStartParameters, MeleeTaskParameters, SpecialAbilityParameters,
  SpecialAbilitySlot, TransportEntryParameters,
};
pub use tasks::{
  Boxed, HeldTask, PLAIN_TASK, TaskHost, TaskType, TasksAlreadySet, adopt, set_tasks, type_index, type_of,
};
pub use text::VmString;
pub use vi_core::call::{Vector2, Vector3, Vector4};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeInfo {
  /// `_0x…`, the hash, for a command nobody has named.
  pub name: &'static str,
  /// The other names the command is known by: the one a GTA V native has, or one this project gave it before.
  pub aliases: &'static [&'static str],
  pub hash: u64,
  /// The evidence for what the name says, from 0 to 100, where the name table has it.
  pub confidence: Option<u8>,
  /// What the command returns or does, in a sentence of the prototypes.
  pub comment: &'static str,
  pub params: &'static [Parameter],
  pub ret: Option<signature::Value>,
  /// What the command's task is of, for an async command: one that returns a task, and takes a token for it and,
  /// last, the index of its type.
  pub task: Option<signature::TaskOf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Parameter {
  pub name: &'static str,
  pub param: signature::Param,
  /// The command takes zero in the cell: no string, no object, no address.
  pub nullable: bool,
}

impl Parameter {
  pub const fn new(name: &'static str, param: signature::Param) -> Self {
    Self {
      name,
      param,
      nullable: false,
    }
  }

  pub const fn nullable(name: &'static str, param: signature::Param) -> Self {
    Self {
      name,
      param,
      nullable: true,
    }
  }
}
