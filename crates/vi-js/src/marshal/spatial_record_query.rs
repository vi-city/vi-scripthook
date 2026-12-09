use rquickjs::{Array, Object, Value};
use vi_natives::{
  SpatialRecordQuery, SpatialVolumePreference, SpatialVolumeRequirement, Vector3, Vector4, signature::Value as Kind,
  types::VolumeHandle,
};

use super::{Cells, lanes, number, packed_records::float32, push_cells, wide, wrong};

pub(super) fn parse(record: &Object<'_>) -> rquickjs::Result<SpatialRecordQuery> {
  let position = vector(record, "position", None)?;
  let mut query = SpatialRecordQuery::around(position);
  let float = |name, default| field(record, name, default, float32, "a finite float32");
  let byte = |name, default| integer(record, name, default, u8::MAX);
  let short = |name, default| integer(record, name, default, u16::MAX);
  let word = |name, default| integer(record, name, default, u32::MAX);
  let bits = |name, default| field(record, name, default, wide, "a bigint or a whole number");
  let flag = |name, default| field(record, name, default, Value::as_bool, "a boolean");
  query.direction = field(
    record,
    "direction",
    query.direction,
    vector4,
    "four finite float32 coordinates",
  )?;
  query.reference_position = vector(record, "referencePosition", Some(query.reference_position))?;
  query.radius = float("radius", query.radius)?;
  query.max_results = short("maxResults", query.max_results)?;
  query.search_flags = byte("searchFlags", query.search_flags)?;
  query.filter_flags = short("filterFlags", query.filter_flags)?;
  query.distance_weight = float("distanceWeight", query.distance_weight)?;
  query.heading_tolerance_degrees = float("headingToleranceDegrees", query.heading_tolerance_degrees)?;
  query.flag112 = flag("flag112", query.flag112)?;
  query.scalar116 = float("scalar116", query.scalar116)?;
  query.options120 = options(record, query.options120)?;
  query.category_flags_a = short("categoryFlagsA", query.category_flags_a)?;
  query.category_flags_b = short("categoryFlagsB", query.category_flags_b)?;
  query.tag_flags_a = bits("tagFlagsA", query.tag_flags_a)?;
  query.tag_flags_b = bits("tagFlagsB", query.tag_flags_b)?;
  query.trait_flags_a = word("traitFlagsA", query.trait_flags_a)?;
  query.trait_flags_b = word("traitFlagsB", query.trait_flags_b)?;
  query.extra_flags_a = word("extraFlagsA", query.extra_flags_a)?;
  query.extra_flags_b = word("extraFlagsB", query.extra_flags_b)?;
  query.location_key = bits("locationKey", query.location_key)?;
  query.scalar176 = float("scalar176", query.scalar176)?;
  query.flag180 = flag("flag180", query.flag180)?;
  query.flag181 = flag("flag181", query.flag181)?;
  query.volume_requirements = filters(record, "volumeRequirements", requirement)?;
  query.volume_preferences = filters(record, "volumePreferences", preference)?;
  Ok(query)
}

fn field<'js, T>(
  record: &Object<'js>,
  name: &str,
  default: T,
  parse: impl FnOnce(&Value<'js>) -> Option<T>,
  expected: &str,
) -> rquickjs::Result<T> {
  let value: Value = record.get(name)?;
  if value.is_undefined() {
    return Ok(default);
  }
  parse(&value).ok_or_else(|| wrong(record.ctx(), name, expected))
}

fn integer<T: Into<u32> + TryFrom<u32>>(record: &Object<'_>, name: &str, default: T, max: T) -> rquickjs::Result<T> {
  let max = max.into();
  field(
    record,
    name,
    default,
    |value| {
      let value = number(value)?;
      if value.fract() != 0.0 || !(0.0..=f64::from(max)).contains(&value) {
        return None;
      }
      T::try_from(value as u32).ok()
    },
    &format!("an integer from 0 to {max}"),
  )
}

fn vector(record: &Object<'_>, name: &str, default: Option<Vector3>) -> rquickjs::Result<Vector3> {
  let value: Value = record.get(name)?;
  if value.is_undefined()
    && let Some(default) = default
  {
    return Ok(default);
  }
  let [x, y, z] = lanes(&value, ["x", "y", "z"])
    .filter(|lanes| lanes.iter().all(|lane| lane.is_finite()))
    .ok_or_else(|| wrong(record.ctx(), name, "three finite float32 coordinates"))?;
  Ok(Vector3::new(x, y, z))
}

fn vector4(value: &Value<'_>) -> Option<Vector4> {
  let [x, y, z, w] = lanes(value, ["x", "y", "z", "w"]).filter(|lanes| lanes.iter().all(|lane| lane.is_finite()))?;
  Some(Vector4 { x, y, z, w })
}

fn options(record: &Object<'_>, default: [bool; 4]) -> rquickjs::Result<[bool; 4]> {
  let value: Value = record.get("options120")?;
  if value.is_undefined() {
    return Ok(default);
  }
  let array = value
    .as_array()
    .filter(|array| array.len() == 4)
    .ok_or_else(|| wrong(record.ctx(), "options120", "four booleans"))?;
  Ok([array.get(0)?, array.get(1)?, array.get(2)?, array.get(3)?])
}

fn filters<'js, T>(
  record: &Object<'js>,
  name: &str,
  parse: impl Fn(&Object<'js>) -> rquickjs::Result<T>,
) -> rquickjs::Result<Vec<T>> {
  let value: Value = record.get(name)?;
  if value.is_undefined() {
    return Ok(Vec::new());
  }
  let array = value
    .as_array()
    .ok_or_else(|| wrong(record.ctx(), name, "an array of volume filters"))?;
  Array::iter::<Object>(array).map(|filter| parse(&filter?)).collect()
}

fn requirement(record: &Object<'_>) -> rquickjs::Result<SpatialVolumeRequirement> {
  let mut cells = Cells::new();
  push_cells(
    record.ctx(),
    "volume",
    Kind::Opaque {
      name: "volumeHandle",
      cells: 1,
    },
    &record.get("volume")?,
    &mut cells,
  )?;
  let handle = cells[0];
  if u32::try_from(handle).is_err() || handle == 0 || handle == u64::from(u32::MAX) {
    return Err(wrong(record.ctx(), "volume", "a non-null 32-bit volume handle"));
  }
  Ok(SpatialVolumeRequirement {
    volume: VolumeHandle([handle]),
    flag8: field(record, "flag8", false, Value::as_bool, "a boolean")?,
  })
}

fn preference(record: &Object<'_>) -> rquickjs::Result<SpatialVolumePreference> {
  let weight = float32(&record.get("weight")?).ok_or_else(|| wrong(record.ctx(), "weight", "a finite float32"))?;
  Ok(SpatialVolumePreference {
    requirement: requirement(record)?,
    weight,
  })
}
