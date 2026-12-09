use rquickjs::{Object, Value};
use vi_natives::{AttachmentBone, AttachmentRotationOrder, PhysicalAttachmentParameters};

use super::{entity_field, packed_records::word_field, read_vector3, wrong};

fn bone(record: &Object<'_>, field: &str) -> rquickjs::Result<AttachmentBone> {
  let value = record.get::<_, Value>(field)?;
  value
    .as_number()
    .filter(|number| number.fract() == 0.0 && (-1.0..=f64::from(i32::MAX)).contains(number))
    .and_then(|index| AttachmentBone::new(index as i32))
    .ok_or_else(|| wrong(record.ctx(), field, "a bone index (-1 or a nonnegative int32)"))
}

pub(super) fn parse(record: &Object<'_>) -> rquickjs::Result<PhysicalAttachmentParameters> {
  let ctx = record.ctx();
  let vector = |field| {
    let vector = read_vector3(ctx, field, &record.get(field)?)?;
    if ![vector.x, vector.y, vector.z].into_iter().all(f32::is_finite) {
      return Err(wrong(ctx, field, "a Vector3 with finite float32 lanes"));
    }
    Ok(vector)
  };
  let rotation_order = u8::try_from(word_field(record, "rotationOrder")?)
    .ok()
    .and_then(AttachmentRotationOrder::new)
    .ok_or_else(|| wrong(ctx, "rotationOrder", "an integer from 0 through 5"))?;
  let float_54 = record
    .get::<_, Value>("float54")?
    .as_number()
    .filter(|&number| (number as f32).is_finite() || number == f64::INFINITY)
    .map(|number| number as f32)
    .ok_or_else(|| wrong(ctx, "float54", "a finite float32 or positive infinity"))?;

  Ok(PhysicalAttachmentParameters {
    parent: entity_field(record, "parent")?,
    parent_offset: vector("parentOffset")?,
    rotation: vector("rotation")?,
    entity_offset: vector("entityOffset")?,
    parent_bone: bone(record, "parentBone")?,
    rotation_order,
    entity_bone: bone(record, "entityBone")?,
    float_54,
    word_58: word_field(record, "word58")?,
    word_5c: word_field(record, "word5c")?,
  })
}
