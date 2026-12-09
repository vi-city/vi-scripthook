use rquickjs::{Array, BigInt, Ctx, Object, Value};
use vi_natives::{CameraStateRecord, EventStartData, SkyCameraSwitchParameters, SpatialContextPositions};

use super::{Cells, dword, number, opaque_from_cells, push_opaque, read_vector3, vector3_object, wide, wrong};

pub(super) fn word_field(record: &Object<'_>, field: &str) -> rquickjs::Result<u32> {
  dword(&record.get(field)?).ok_or_else(|| wrong(record.ctx(), field, "a 32-bit integer"))
}

pub(super) fn byte_field(record: &Object<'_>, field: &str) -> rquickjs::Result<u8> {
  u8::try_from(word_field(record, field)?).map_err(|_| wrong(record.ctx(), field, "an unsigned byte"))
}

fn wide_field(record: &Object<'_>, field: &str) -> rquickjs::Result<u64> {
  wide(&record.get(field)?).ok_or_else(|| wrong(record.ctx(), field, "a bigint or a whole number"))
}

pub(super) fn float32(value: &Value<'_>) -> Option<f32> {
  number(value)
    .map(|value| value as f32)
    .filter(|value| value.is_finite())
}

pub(super) fn push_spatial_context_positions(
  ctx: &Ctx<'_>,
  name: &str,
  value: &Value<'_>,
  cells: &mut Cells,
) -> rquickjs::Result<()> {
  let record = value
    .as_object()
    .ok_or_else(|| wrong(ctx, name, "a pair of positions"))?;
  let positions = SpatialContextPositions {
    primary: read_vector3(ctx, "primary", &record.get("primary")?)?,
    secondary: read_vector3(ctx, "secondary", &record.get("secondary")?)?,
  };
  cells.extend(positions.to_cells());
  Ok(())
}

pub(super) fn push_camera_state(
  ctx: &Ctx<'_>,
  name: &str,
  value: &Value<'_>,
  cells: &mut Cells,
) -> rquickjs::Result<()> {
  let expected = || wrong(ctx, name, "an array of eight finite float32 values");
  let array = value.as_array().filter(|array| array.len() == 8).ok_or_else(expected)?;
  let mut state = [0.0; 8];
  for (index, field) in state.iter_mut().enumerate() {
    *field = float32(&array.get(index)?).ok_or_else(expected)?;
  }
  cells.extend(CameraStateRecord(state).to_cells());
  Ok(())
}

pub(super) fn push_sky_camera_switch(
  ctx: &Ctx<'_>,
  name: &str,
  value: &Value<'_>,
  cells: &mut Cells,
) -> rquickjs::Result<()> {
  let record = value
    .as_object()
    .ok_or_else(|| wrong(ctx, name, "sky-camera switch parameters"))?;
  let byte = |field| u8::try_from(word_field(record, field)?).map_err(|_| wrong(ctx, field, "an unsigned byte"));
  let state = SkyCameraSwitchParameters {
    origin: read_vector3(ctx, "origin", &record.get("origin")?)?,
    destination: read_vector3(ctx, "destination", &record.get("destination")?)?,
    source_model_key: wide_field(record, "sourceModelKey")?,
    destination_model_key: wide_field(record, "destinationModelKey")?,
    float30: float32(&record.get("float30")?).ok_or_else(|| wrong(ctx, "float30", "a finite float32 value"))?,
    byte34: byte("byte34")?,
    byte35: byte("byte35")?,
    options: word_field(record, "options")?,
    switch_type: word_field(record, "switchType")?,
  };
  cells.extend(state.to_cells());
  Ok(())
}

pub(super) fn push_event_start(
  ctx: &Ctx<'_>,
  name: &str,
  value: &Value<'_>,
  cells: &mut Cells,
) -> rquickjs::Result<()> {
  let record = value
    .as_object()
    .ok_or_else(|| wrong(ctx, name, "an event-start record"))?;
  let mut guid = Cells::new();
  let content_id: Value<'_> = record.get("contentId")?;
  if content_id.is_undefined() || push_opaque(&content_id, 2, &mut guid).is_none() {
    return Err(wrong(ctx, "contentId", "a Guid128 or null"));
  }
  let playthrough_id = wide_field(record, "playthroughId")?;
  let data = EventStartData {
    trigger_type: word_field(record, "triggerType")?,
    content_id: [
      guid[0] as u32,
      (guid[0] >> 32) as u32,
      guid[1] as u32,
      (guid[1] >> 32) as u32,
    ],
    event_variant: word_field(record, "eventVariant")?,
    event_type: word_field(record, "eventType")?,
    event_subtype: word_field(record, "eventSubtype")?,
    playthrough_id: [playthrough_id as u32, (playthrough_id >> 32) as u32],
    mission_giver: word_field(record, "missionGiver")?,
    launch_method: word_field(record, "launchMethod")?,
    vehicle_name: word_field(record, "vehicleName")?,
  };
  cells.extend(data.to_cells());
  Ok(())
}

pub(super) fn camera_state_from_cells<'js>(ctx: &Ctx<'js>, cells: &[u64]) -> rquickjs::Result<Value<'js>> {
  let state = CameraStateRecord::from_cells(std::array::from_fn(|index| cells[index]));
  let array = Array::new(ctx.clone())?;
  for (index, field) in state.0.into_iter().enumerate() {
    array.set(index, field)?;
  }
  Ok(array.into_value())
}

pub(super) fn sky_camera_switch_from_cells<'js>(ctx: &Ctx<'js>, cells: &[u64]) -> rquickjs::Result<Value<'js>> {
  let state = SkyCameraSwitchParameters::from_cells(std::array::from_fn(|index| cells[index]));
  let record = Object::new(ctx.clone())?;
  record.set("origin", vector3_object(ctx, state.origin)?)?;
  record.set("destination", vector3_object(ctx, state.destination)?)?;
  record.set("sourceModelKey", BigInt::from_u64(ctx.clone(), state.source_model_key)?)?;
  record.set(
    "destinationModelKey",
    BigInt::from_u64(ctx.clone(), state.destination_model_key)?,
  )?;
  record.set("float30", state.float30)?;
  record.set("byte34", state.byte34)?;
  record.set("byte35", state.byte35)?;
  record.set("options", f64::from(state.options))?;
  record.set("switchType", f64::from(state.switch_type))?;
  Ok(record.into_value())
}

pub(super) fn event_start_from_cells<'js>(ctx: &Ctx<'js>, cells: &[u64]) -> rquickjs::Result<Value<'js>> {
  let data = EventStartData::from_cells(std::array::from_fn(|index| cells[index]));
  let guid = [(cells[0] >> 32) | (cells[1] << 32), (cells[1] >> 32) | (cells[2] << 32)];
  let record = Object::new(ctx.clone())?;
  record.set("triggerType", f64::from(data.trigger_type))?;
  record.set("contentId", opaque_from_cells(ctx, &guid)?)?;
  record.set("eventVariant", f64::from(data.event_variant))?;
  record.set("eventType", f64::from(data.event_type))?;
  record.set("eventSubtype", f64::from(data.event_subtype))?;
  record.set("playthroughId", BigInt::from_u64(ctx.clone(), cells[4])?)?;
  record.set("missionGiver", f64::from(data.mission_giver))?;
  record.set("launchMethod", f64::from(data.launch_method))?;
  record.set("vehicleName", f64::from(data.vehicle_name))?;
  Ok(record.into_value())
}
