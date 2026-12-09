use std::ffi::CString;

use rquickjs::{Ctx, Object, Value};
use vi_natives::{
  DescriptorQueueRequest, InteractionActionSettings, LinkedEntriesDescriptor, PreparedInputRecord, TaskSlotTarget,
  UiStateEventData, VehicleManagementEventData, signature::InputRecord,
};

use super::{descriptors, dword, packed_records::word_field, wide, wrong};

pub(crate) enum ParsedInputRecord {
  Interaction(InteractionActionSettings<CString>),
  Vehicle(VehicleManagementEventData<Vec<u32>>),
  Ui(UiStateEventData<Vec<u32>>),
  Linked(LinkedEntriesDescriptor),
  Queue(DescriptorQueueRequest),
  TaskSlot(TaskSlotTarget),
}

fn words(record: &Object<'_>, field: &str, limit: usize) -> rquickjs::Result<Vec<u32>> {
  let value: Value<'_> = record.get(field)?;
  let expected = || wrong(record.ctx(), field, "an array of 32-bit integers");
  let array = value.as_array().ok_or_else(expected)?;
  (0..array.len().min(limit))
    .map(|index| dword(&array.get(index)?).ok_or_else(expected))
    .collect()
}

fn interaction(record: &Object<'_>) -> rquickjs::Result<InteractionActionSettings<CString>> {
  let fields: Value<'_> = record.get("fields")?;
  let expected = || wrong(record.ctx(), "fields", "four 32-bit integers");
  let array = fields
    .as_array()
    .filter(|array| array.len() == 4)
    .ok_or_else(expected)?;
  let mut fields = [0; 4];
  for (index, field) in fields.iter_mut().enumerate() {
    *field = dword(&array.get(index)?).ok_or_else(expected)?;
  }
  let text: Value<'_> = record.get("text")?;
  let text = if text.is_null() {
    None
  } else {
    let expected = || wrong(record.ctx(), "text", "a string without NUL characters or null");
    let string = text.as_string().ok_or_else(expected)?.to_string()?;
    Some(CString::new(string).map_err(|_| expected())?)
  };
  Ok(InteractionActionSettings { fields, text })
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
    }
  }
}
