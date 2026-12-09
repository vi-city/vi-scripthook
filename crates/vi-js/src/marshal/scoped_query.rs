use rquickjs::{Ctx, Object, Value};
use vi_natives::{
  ScopedQueryFilter, ScopedQueryFilterDetail, ScopedQueryScalar, ScopedQueryTransform, ScopedRecordQueryParameters,
  ScopedRecordQueryResult, Vector3,
};

use super::{
  dword, entity_field,
  packed_records::{byte_field, float32, word_field},
  read_vector3, scoped_options, wrong,
};

fn nullable<'js, T>(
  record: &Object<'js>,
  field: &str,
  read: impl FnOnce(Value<'js>) -> rquickjs::Result<T>,
) -> rquickjs::Result<Option<T>> {
  let value = record.get::<_, Value>(field)?;
  if value.is_null() {
    Ok(None)
  } else {
    read(value).map(Some)
  }
}

fn nullable_record<'js, T>(
  record: &Object<'js>,
  field: &str,
  parse: impl FnOnce(&Object<'js>) -> rquickjs::Result<T>,
) -> rquickjs::Result<Option<T>> {
  nullable(record, field, |value| {
    parse(
      value
        .as_object()
        .ok_or_else(|| wrong(record.ctx(), field, "an object or null"))?,
    )
  })
}

fn vector(record: &Object<'_>, field: &str) -> rquickjs::Result<Vector3> {
  let vector = read_vector3(record.ctx(), field, &record.get(field)?)?;
  if ![vector.x, vector.y, vector.z].into_iter().all(f32::is_finite) {
    return Err(wrong(record.ctx(), field, "a Vector3 with finite float32 lanes"));
  }
  Ok(vector)
}

fn scalar(record: &Object<'_>) -> rquickjs::Result<ScopedQueryScalar> {
  match record.get::<_, String>("kind")?.as_str() {
    "boolean" => {
      let value = record.get::<_, Value>("value")?;
      value
        .as_bool()
        .map(ScopedQueryScalar::Boolean)
        .ok_or_else(|| wrong(record.ctx(), "value", "a boolean"))
    }
    "number" => Ok(ScopedQueryScalar::Number(word_field(record, "value")?)),
    _ => Err(wrong(record.ctx(), "scalar.kind", "boolean or number")),
  }
}

fn detail(record: &Object<'_>) -> rquickjs::Result<ScopedQueryFilterDetail> {
  let flag = |field| {
    nullable(record, field, |value| {
      value
        .as_bool()
        .ok_or_else(|| wrong(record.ctx(), field, "a boolean or null"))
    })
  };
  Ok(ScopedQueryFilterDetail {
    vector: vector(record, "vector")?,
    option_4d: flag("option4d")?,
    option_4f: flag("option4f")?,
    byte_50: byte_field(record, "byte50")?,
    byte_54: byte_field(record, "byte54")?,
  })
}

fn filter(record: &Object<'_>) -> rquickjs::Result<ScopedQueryFilter> {
  let scalar = |field| {
    nullable(record, field, |value| {
      float32(&value).ok_or_else(|| wrong(record.ctx(), field, "a finite float32 or null"))
    })
  };
  Ok(ScopedQueryFilter {
    flags: word_field(record, "flags")?,
    float_30: scalar("float30")?,
    float_38: scalar("float38")?,
    detail: nullable_record(record, "detail", detail)?,
    options: scoped_options::parse(&record.get::<_, Object>("options")?)?,
  })
}

fn transform(record: &Object<'_>) -> rquickjs::Result<ScopedQueryTransform> {
  let position = vector(record, "position")?;
  let vector_c0 = vector(record, "vectorC0")?;
  match record.get::<_, String>("kind")?.as_str() {
    "position" => Ok(ScopedQueryTransform::Position { position, vector_c0 }),
    "entity" => {
      let entity = entity_field(record, "entity")?.ok_or_else(|| wrong(record.ctx(), "entity", "an Entity"))?;
      let bone_key = nullable(record, "boneKey", |value| {
        dword(&value)
          .filter(|&key| key != 0)
          .ok_or_else(|| wrong(record.ctx(), "boneKey", "a nonzero bone hash or null"))
      })?;
      Ok(ScopedQueryTransform::Entity {
        entity,
        bone_key,
        position,
        vector_c0,
        mode: byte_field(record, "mode")?,
      })
    }
    _ => Err(wrong(record.ctx(), "transform.kind", "position or entity")),
  }
}

pub(super) fn parse(record: &Object<'_>) -> rquickjs::Result<ScopedRecordQueryParameters> {
  Ok(ScopedRecordQueryParameters {
    scalar: nullable_record(record, "scalar", scalar)?,
    target: nullable_record(record, "target", scoped_options::parse_target)?,
    filter: filter(&record.get::<_, Object>("filter")?)?,
    transform: nullable_record(record, "transform", transform)?,
  })
}

pub(super) fn result_from_cells<'js>(ctx: &Ctx<'js>, cells: [u64; 2]) -> rquickjs::Result<Value<'js>> {
  let result = ScopedRecordQueryResult::from_cells(cells);
  let record = Object::new(ctx.clone())?;
  record.set("initialized", result.initialized())?;
  record.set("value", f64::from(result.value()))?;
  record.set("tag", result.tag())?;
  Ok(record.into_value())
}
