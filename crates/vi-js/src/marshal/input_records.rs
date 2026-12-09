use std::ffi::CString;

use rquickjs::{Ctx, Object, Value};
use vi_natives::{
  DescriptorQueueRequest, EntityOrPositionSpatialRequest, IkPointAtParameters, InteractionActionSettings,
  LinkedEntriesDescriptor, MeleeTaskParameters, ObjectComponentSpatialDescriptor, PhysicalAttachmentParameters,
  PreparedInputRecord, RenderRecordParameters, ScopedRecordOptions, ScopedRecordQueryParameters,
  SpatialCollectionRequest, SpatialRecordQuery, SpecialAbilityParameters, TaskSlotTarget, TrackedLookupRecord,
  TransportEntryParameters, UiStateEventData, VehicleManagementEventData, VolumeLockRequest, signature::InputRecord,
};

use super::{
  descriptors, dword_tuple, packed_records::word_field, physical_attachment, render_record, scoped_options,
  scoped_query, spatial_record_query, spatial_requests, task_requests, transport, wide, words, wrong,
};

pub(crate) enum ParsedInputRecord {
  Interaction(InteractionActionSettings<CString>),
  Vehicle(VehicleManagementEventData<Vec<u32>>),
  Ui(UiStateEventData<Vec<u32>>),
  Linked(LinkedEntriesDescriptor),
  Queue(DescriptorQueueRequest),
  TaskSlot(TaskSlotTarget),
  EntityOrPositionSpatial(EntityOrPositionSpatialRequest),
  SpatialCollection(SpatialCollectionRequest<Vec<u32>>),
  SpatialRecordQuery(Box<SpatialRecordQuery>),
  VolumeLock(VolumeLockRequest<Vec<u32>>),
  Melee(MeleeTaskParameters),
  IkPointAt(IkPointAtParameters),
  TrackedLookup(TrackedLookupRecord),
  Render(RenderRecordParameters),
  PhysicalAttachment(PhysicalAttachmentParameters),
  ObjectComponentSpatial(ObjectComponentSpatialDescriptor),
  ScopedQuery(ScopedRecordQueryParameters),
  SpecialAbility(SpecialAbilityParameters),
  Transport(TransportEntryParameters<CString>),
  ScopedOptions(ScopedRecordOptions),
}

fn interaction(record: &Object<'_>) -> rquickjs::Result<InteractionActionSettings<CString>> {
  let fields = dword_tuple(record, "fields")?;
  Ok(InteractionActionSettings {
    fields,
    text: optional_text(&record.get("text")?, "text")?,
  })
}

pub(super) fn optional_text(value: &Value<'_>, name: &str) -> rquickjs::Result<Option<CString>> {
  if value.is_null() {
    return Ok(None);
  }
  let expected = || wrong(value.ctx(), name, "a string without NUL characters or null");
  let text = value.as_string().ok_or_else(expected)?.to_string()?;
  Ok(Some(CString::new(text).map_err(|_| expected())?))
}

impl ParsedInputRecord {
  pub(crate) fn parse(ctx: &Ctx<'_>, name: &str, kind: InputRecord, given: &Value<'_>) -> rquickjs::Result<Self> {
    let record = given.as_object().ok_or_else(|| wrong(ctx, name, "a record object"))?;
    let word = |field| word_field(record, field);
    Ok(match kind {
      InputRecord::InteractionActionSettings => Self::Interaction(interaction(record)?),
      InputRecord::VehicleManagementEventData => Self::Vehicle(VehicleManagementEventData {
        action_type: word("actionType")?,
        action_subtype: word("actionSubtype")?,
        vehicle_name: word("vehicleName")?,
        vehicle_labels: words(
          record,
          "vehicleLabels",
          VehicleManagementEventData::<Vec<u32>>::LABEL_LIMIT,
        )?,
      }),
      InputRecord::UiStateEventData => Self::Ui(UiStateEventData {
        ui_type: word("uiType")?,
        ui_subtype: word("uiSubtype")?,
        object_names: words(record, "objectNames", UiStateEventData::<Vec<u32>>::OBJECT_LIMIT)?,
        object_text_names: words(record, "objectTextNames", UiStateEventData::<Vec<u32>>::OBJECT_LIMIT)?,
        navigation_id: wide(&record.get("navigationId")?)
          .ok_or_else(|| wrong(ctx, "navigationId", "a bigint or a whole number"))?,
      }),
      InputRecord::LinkedEntriesDescriptor => Self::Linked(descriptors::linked(record)?),
      InputRecord::DescriptorQueueRequest => Self::Queue(descriptors::queued(record)?),
      InputRecord::TaskSlotTarget => Self::TaskSlot(descriptors::task_slot(record)?),
      InputRecord::EntityOrPositionSpatialRequest => {
        Self::EntityOrPositionSpatial(spatial_requests::entity_or_position(record)?)
      }
      InputRecord::SpatialCollectionRequest => Self::SpatialCollection(spatial_requests::collection(record)?),
      InputRecord::SpatialRecordQuery => Self::SpatialRecordQuery(Box::new(spatial_record_query::parse(record)?)),
      InputRecord::VolumeLockRequest => Self::VolumeLock(spatial_requests::volume_lock(record)?),
      InputRecord::MeleeTaskParameters => Self::Melee(task_requests::melee(record)?),
      InputRecord::IkPointAtParameters => Self::IkPointAt(task_requests::point_at(record)?),
      InputRecord::TrackedLookupRecord => Self::TrackedLookup(descriptors::tracked_lookup(record)?),
      InputRecord::RenderRecordParameters => Self::Render(render_record::parse(record)?),
      InputRecord::PhysicalAttachmentParameters => Self::PhysicalAttachment(physical_attachment::parse(record)?),
      InputRecord::ObjectComponentSpatialDescriptor => {
        Self::ObjectComponentSpatial(descriptors::object_component_spatial(record)?)
      }
      InputRecord::SpecialAbilityParameters => Self::SpecialAbility(task_requests::special_ability(record)?),
      InputRecord::TransportEntryParameters => Self::Transport(transport::parse(record)?),
      InputRecord::ScopedRecordOptions => Self::ScopedOptions(scoped_options::parse(record)?),
      InputRecord::ScopedRecordQueryParameters => Self::ScopedQuery(scoped_query::parse(record)?),
    })
  }

  pub(crate) fn prepare(&self) -> PreparedInputRecord<'_> {
    match self {
      Self::Interaction(record) => record.prepare(),
      Self::Vehicle(record) => record.prepare(),
      Self::Ui(record) => record.prepare(),
      Self::Linked(record) => record.prepare(),
      Self::Queue(record) => record.prepare(),
      Self::TaskSlot(record) => record.prepare(),
      Self::EntityOrPositionSpatial(record) => record.prepare(),
      Self::SpatialCollection(record) => record.prepare(),
      Self::SpatialRecordQuery(record) => record.prepare(),
      Self::VolumeLock(record) => record.prepare(),
      Self::Melee(record) => record.prepare(),
      Self::IkPointAt(record) => record.prepare(),
      Self::TrackedLookup(record) => record.prepare(),
      Self::Render(record) => record.prepare(),
      Self::PhysicalAttachment(record) => record.prepare(),
      Self::ObjectComponentSpatial(record) => record.prepare(),
      Self::SpecialAbility(record) => record.prepare(),
      Self::Transport(record) => record.prepare(),
      Self::ScopedOptions(record) => record.prepare(),
      Self::ScopedQuery(record) => record.prepare(),
    }
  }

  pub(crate) fn spatial_query(&self) -> Option<&SpatialRecordQuery> {
    match self {
      Self::SpatialRecordQuery(query) => Some(query),
      _ => None,
    }
  }
}
