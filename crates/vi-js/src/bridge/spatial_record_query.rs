use rquickjs::{Ctx, Exception};

use crate::marshal::ParsedInputRecord;

pub(super) fn with_volumes<T>(
  ctx: &Ctx<'_>,
  records: &[ParsedInputRecord],
  call: impl FnOnce() -> rquickjs::Result<T>,
) -> rquickjs::Result<T> {
  if let Some(query) = records.iter().find_map(ParsedInputRecord::spatial_query) {
    vi_natives::with_spatial_volumes(query, call).map_err(|error| Exception::throw_message(ctx, &error.to_string()))?
  } else {
    call()
  }
}
