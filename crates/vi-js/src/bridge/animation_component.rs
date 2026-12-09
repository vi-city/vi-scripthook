use rquickjs::{Ctx, Exception, Object, Value};
use vi_natives::{
  animation_component::{self as api, APPLY_FLOAT_PAIRS, APPLY_VECTORS, EntryError, Kind, PackedEntry},
  signature::Value as CellType,
  types::Entity,
};

use super::animation::unsigned32;
use crate::marshal::{self, Cells};

pub(crate) fn handles(hash: u64) -> bool {
  matches!(hash, APPLY_VECTORS | APPLY_FLOAT_PAIRS)
}

pub(super) fn signature(hash: u64) -> Option<String> {
  match hash {
    APPLY_VECTORS => Some("(entity: Entity, entries: readonly AnimationVectorEntry[]): void".to_owned()),
    APPLY_FLOAT_PAIRS => Some("(entity: Entity, entries: readonly AnimationFloatPairEntry[]): void".to_owned()),
    _ => None,
  }
}

pub(super) fn call<'js>(ctx: &Ctx<'js>, hash: u64, args: &[Value<'js>]) -> rquickjs::Result<Value<'js>> {
  let [given, entries] = args else {
    return Err(Exception::throw_type(
      ctx,
      "Expected an Entity and an array of animation entries",
    ));
  };
  let kind = if hash == APPLY_VECTORS {
    Kind::Vector
  } else {
    Kind::FloatPair
  };
  let mut cells = Cells::new();
  if !given.is_string() {
    return Err(Exception::throw_type(ctx, "entity must be an Entity handle"));
  }
  marshal::push_cells(
    ctx,
    "entity",
    CellType::Opaque {
      name: "entity",
      cells: 2,
    },
    given,
    &mut cells,
  )?;
  let entity = Entity([cells[0], cells[1]]);
  if entity.is_null() {
    return Err(Exception::throw_type(ctx, "entity must be a nonzero Entity handle"));
  }
  let entries = entries
    .as_array()
    .ok_or_else(|| Exception::throw_type(ctx, "entries must be an array"))?;
  let length = entries.len();
  let mut packed = Vec::new();
  packed
    .try_reserve_exact(length)
    .map_err(|_| Exception::throw_range(ctx, "Could not allocate animation entries"))?;
  for index in 0..length {
    let object: Object<'js> = entries.get(index)?;
    packed.push(entry(ctx, kind, &object)?);
  }
  api::apply(entity, kind, &packed).map_err(|error| Exception::throw_message(ctx, &error.to_string()))?;
  Ok(Value::new_undefined(ctx.clone()))
}

fn entry<'js>(ctx: &Ctx<'js>, kind: Kind, object: &Object<'js>) -> rquickjs::Result<PackedEntry> {
  let byte = |name| -> rquickjs::Result<u8> {
    let given: Value<'js> = object.get(name)?;
    unsigned32(&given)
      .and_then(|number| u8::try_from(number).ok())
      .ok_or_else(|| Exception::throw_range(ctx, &format!("{name} must be between 0 and 255")))
  };
  let index = byte("index")?;
  let channel = byte("channel")?;
  let value: Value<'js> = object.get("value")?;
  let packed = match kind {
    Kind::Vector => {
      let lanes = marshal::lanes(&value, ["x", "y", "z", "w"])
        .ok_or_else(|| Exception::throw_type(ctx, "value must be a Vector4"))?;
      PackedEntry::vector(index, channel, lanes)
    }
    Kind::FloatPair => {
      let pair =
        marshal::lanes(&value, ["x", "y"]).ok_or_else(|| Exception::throw_type(ctx, "value must be a Vector2Like"))?;
      PackedEntry::float_pair(index, channel, pair)
    }
  };
  packed.map_err(|error| match error {
    EntryError::Channel(_) => Exception::throw_range(ctx, "channel must be between 0 and 3"),
    EntryError::Index { index, channel } => {
      Exception::throw_range(ctx, &format!("Animation index {index} is outside channel {channel}"))
    }
    EntryError::NonFinite => Exception::throw_range(ctx, "value must have finite float32 lanes"),
  })
}
