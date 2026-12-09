use rquickjs::{Ctx, Exception, Object, Value};
use vi_natives::{GpsDestination, GpsRequest, GpsRequestError, ScriptContextSlotFlags, signature::Value as Kind};

use crate::marshal::{self, Cells};

pub(super) fn read<'js>(ctx: &Ctx<'js>, name: &str, value: Option<&Value<'js>>) -> rquickjs::Result<GpsRequest> {
  let object = value
    .and_then(Value::as_object)
    .filter(|object| !object.is_array())
    .ok_or_else(|| Exception::throw_type(ctx, &format!("{name}: expected a GpsRequest object")))?;
  let slot = unsigned(object, "slot")?
    .filter(|slot| *slot < 4)
    .ok_or_else(|| Exception::throw_type(ctx, &GpsRequestError::Slot.to_string()))? as u8;
  let destination = destination(ctx, &object.get("destination")?)?;
  let flags: Value<'js> = object.get("flags")?;
  let flags = if flags.is_undefined() {
    None
  } else {
    let mut cells = Cells::new();
    marshal::push_cells(ctx, "flags", Kind::ScriptContextSlotFlags, &flags, &mut cells)?;
    Some(ScriptContextSlotFlags::from_cells(std::array::from_fn(|index| {
      cells[index]
    })))
  };
  Ok(GpsRequest {
    slot,
    destination,
    style: unsigned(object, "style")?,
    options: unsigned(object, "options")?,
    flags,
  })
}

fn destination<'js>(ctx: &Ctx<'js>, value: &Value<'js>) -> rquickjs::Result<GpsDestination> {
  let object = value
    .as_object()
    .filter(|object| !object.is_array())
    .ok_or_else(|| Exception::throw_type(ctx, "GPS destination must be an object"))?;
  let kind = object.get::<_, String>("kind")?;
  match kind.as_str() {
    "position" => Ok(GpsDestination::Position {
      position: marshal::read_vector3(ctx, "position", &object.get("position")?)?,
      entity: marshal::optional_entity_field(object, "entity")?,
    }),
    "blip" => {
      let blip =
        unsigned(object, "blip")?.ok_or_else(|| Exception::throw_type(ctx, &GpsRequestError::Blip.to_string()))?;
      Ok(GpsDestination::Blip { blip })
    }
    "points" => points(ctx, object),
    "waypointRecording" | "assistedWaypointRecording" => {
      let recording_key = unsigned(object, "recordingKey")?
        .ok_or_else(|| Exception::throw_type(ctx, &GpsRequestError::RecordingKey.to_string()))?;
      let route_option = object.get::<_, Option<bool>>("routeOption")?.unwrap_or(true);
      Ok(if kind == "waypointRecording" {
        GpsDestination::WaypointRecording {
          recording_key,
          route_option,
        }
      } else {
        GpsDestination::AssistedWaypointRecording {
          recording_key,
          route_option,
        }
      })
    }
    _ => Err(Exception::throw_type(ctx, "Unknown GPS destination kind")),
  }
}

fn points<'js>(ctx: &Ctx<'js>, object: &Object<'js>) -> rquickjs::Result<GpsDestination> {
  let value: Value<'js> = object.get("points")?;
  let array = value
    .as_array()
    .filter(|array| (1..=GpsRequest::MAX_POINTS).contains(&array.len()))
    .ok_or_else(|| Exception::throw_type(ctx, &GpsRequestError::PointCount.to_string()))?;
  let points = array
    .iter::<Value<'js>>()
    .map(|value| marshal::read_vector3(ctx, "GPS point", &value?))
    .collect::<rquickjs::Result<Vec<_>>>()?;
  let route_option = object.get::<_, Option<bool>>("routeOption")?.unwrap_or(false);
  Ok(GpsDestination::Points { points, route_option })
}

fn unsigned(object: &Object<'_>, key: &str) -> rquickjs::Result<Option<u32>> {
  let value: Value<'_> = object.get(key)?;
  if value.is_undefined() {
    return Ok(None);
  }
  marshal::number(&value)
    .filter(|number| number.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(number))
    .map(|number| Some(number as u32))
    .ok_or_else(|| Exception::throw_type(object.ctx(), &format!("{key}: expected an unsigned 32-bit integer")))
}
