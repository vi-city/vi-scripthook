use rquickjs::{Ctx, Exception, Object, Value};
use vi_natives::{AnimationData, Vector3};

use crate::marshal;

pub(super) fn lay<'js>(
  ctx: &Ctx<'js>,
  name: &str,
  given: Option<&Value<'js>>,
  data: &mut Option<Box<AnimationData>>,
) -> rquickjs::Result<()> {
  if data.is_some() {
    return Err(Exception::throw_message(
      ctx,
      "Multiple AnimationData arguments in one call are unsupported",
    ));
  }
  let object = given
    .and_then(Value::as_object)
    .filter(|object| !object.is_array())
    .ok_or_else(|| Exception::throw_type(ctx, &format!("{name}: expected an AnimationData object")))?;
  *data = Some(Box::new(parse(ctx, object)?));
  Ok(())
}

fn parse<'js>(ctx: &Ctx<'js>, object: &Object<'js>) -> rquickjs::Result<AnimationData> {
  let defaults = AnimationData::default();
  let dictionary = field(ctx, object, "dictionary", None, unsigned32, "an unsigned 32-bit hash")?;
  let clip = field(ctx, object, "clip", None, unsigned32, "an unsigned 32-bit hash")?;
  let float = |name, default| field(ctx, object, name, Some(default), float32, "a finite float32");
  let word = |name, default| {
    field(
      ctx,
      object,
      name,
      Some(default),
      unsigned32,
      "an unsigned 32-bit integer",
    )
  };
  let signed = |name, default| field(ctx, object, name, Some(default), signed32, "a signed 32-bit integer");
  let flags = |name, default| {
    field(
      ctx,
      object,
      name,
      Some(default),
      wide_flags,
      "a bigint or a safe whole number",
    )
  };
  let flag = |name, default| field(ctx, object, name, Some(default), Value::as_bool, "a boolean");
  Ok(AnimationData {
    dictionary,
    clip,
    start_phase: float("startPhase", defaults.start_phase)?,
    scalar14: float("scalar14", defaults.scalar14)?,
    scalar18: float("scalar18", defaults.scalar18)?,
    tag1c: word("tag1C", defaults.tag1c)?,
    blend_in: float("blendIn", defaults.blend_in)?,
    blend_out: float("blendOut", defaults.blend_out)?,
    duration: signed("duration", defaults.duration)?,
    options34: word("options34", defaults.options34)?,
    flags38: flags("flags38", defaults.flags38)?,
    flags40: flags("flags40", defaults.flags40)?,
    flags48: flags("flags48", defaults.flags48)?,
    float50: float("float50", defaults.float50)?,
    word54: signed("word54", defaults.word54)?,
    position: vector(ctx, object, "position", defaults.position)?,
    rotation: vector(ctx, object, "rotation", defaults.rotation)?,
    context78: word("context78", defaults.context78)?,
    context7c: word("context7C", defaults.context7c)?,
    context80: word("context80", defaults.context80)?,
    options84: word("options84", defaults.options84)?,
    flag88: flag("flag88", defaults.flag88)?,
    flag89: flag("flag89", defaults.flag89)?,
    flag8a: flag("flag8A", defaults.flag8a)?,
  })
}

fn field<'js, T>(
  ctx: &Ctx<'js>,
  object: &Object<'js>,
  name: &str,
  default: Option<T>,
  parse: impl FnOnce(&Value<'js>) -> Option<T>,
  expected: &str,
) -> rquickjs::Result<T> {
  let value: Value = object.get(name)?;
  if value.is_undefined()
    && let Some(default) = default
  {
    return Ok(default);
  }
  parse(&value).ok_or_else(|| Exception::throw_type(ctx, &format!("AnimationData.{name}: expected {expected}")))
}

fn vector<'js>(ctx: &Ctx<'js>, object: &Object<'js>, name: &str, default: Vector3) -> rquickjs::Result<Vector3> {
  let value: Value = object.get(name)?;
  if value.is_undefined() {
    return Ok(default);
  }
  let vector = marshal::read_vector3(ctx, &format!("AnimationData.{name}"), &value)?;
  if [vector.x, vector.y, vector.z].iter().all(|lane| lane.is_finite()) {
    Ok(vector)
  } else {
    Err(Exception::throw_type(
      ctx,
      &format!("AnimationData.{name}: expected finite float32 coordinates"),
    ))
  }
}

fn unsigned32(value: &Value<'_>) -> Option<u32> {
  let value = marshal::number(value)?;
  (value.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(&value)).then_some(value as u32)
}

fn signed32(value: &Value<'_>) -> Option<i32> {
  let value = marshal::number(value)?;
  (value.fract() == 0.0 && (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&value)).then_some(value as i32)
}

fn float32(value: &Value<'_>) -> Option<f32> {
  let value = marshal::number(value)? as f32;
  value.is_finite().then_some(value)
}

fn wide_flags(value: &Value<'_>) -> Option<u64> {
  const MAX_SAFE: f64 = 9_007_199_254_740_991.0;
  if value.as_number().is_some_and(|value| value.abs() > MAX_SAFE) {
    return None;
  }
  marshal::wide(value)
}

pub(super) fn with_argument<T>(
  ctx: &Ctx<'_>,
  animation: Option<(usize, &AnimationData)>,
  cells: &mut [u64],
  call: impl FnOnce(&mut [u64]) -> rquickjs::Result<T>,
) -> rquickjs::Result<T> {
  let Some((slot, data)) = animation else {
    return call(cells);
  };
  vi_natives::with_animation_data(data, |object| {
    cells[slot] = object.as_cell();
    call(cells)
  })
  .ok_or_else(|| Exception::throw_message(ctx, "AnimationData is unavailable on this script thread"))?
}
