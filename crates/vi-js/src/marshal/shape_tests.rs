use rquickjs::{Ctx, Exception, Value};
use vi_natives::{ShapeTestEntityList, types::Entity};

use super::{Cells, push_opaque, wrong};

pub(crate) fn shape_test_entity_list(
  ctx: &Ctx<'_>,
  field: &str,
  value: &Value<'_>,
) -> rquickjs::Result<ShapeTestEntityList> {
  let expected = || wrong(ctx, field, "an array of Entity handles");
  let array = value.as_array().ok_or_else(expected)?;
  let mut entities = Vec::new();
  let mut cells = Cells::new();
  for index in 0..array.len() {
    let value: Value<'_> = array.get(index)?;
    if !value.is_string() || push_opaque(&value, 2, &mut cells).is_none() {
      return Err(expected());
    }
    entities
      .try_reserve(1)
      .map_err(|error| Exception::throw_range(ctx, &error.to_string()))?;
    entities.push(Entity([cells[0], cells[1]]));
    cells.clear();
  }
  ShapeTestEntityList::new(&entities).map_err(|error| Exception::throw_range(ctx, &error.to_string()))
}
