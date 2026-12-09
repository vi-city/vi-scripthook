use rquickjs::{Ctx, Object, Value};
use vi_natives::signature::Value as Kind;

use super::managed_output::CopyError;
use crate::marshal;

const WORD_OFFSETS: [usize; 6] = [12, 16, 20, 24, 28, 32];

pub(super) struct GamerDetails {
  handle: [u64; 2],
  display_name: String,
  words: [u32; WORD_OFFSETS.len()],
  byte48: u8,
}

impl GamerDetails {
  pub(super) fn copy(cells: &[u64; 16], name: Option<String>) -> Result<Option<Self>, CopyError> {
    let Some(display_name) = name else {
      return if cells[..7].iter().all(|&cell| cell == 0) {
        Ok(None)
      } else {
        Err(CopyError::MissingGamerName)
      };
    };
    // The handle occupies 12 bytes; the high word of the second cell is a separate property.
    Ok(Some(Self {
      handle: [cells[0], u64::from(cells[1] as u32)],
      display_name,
      words: WORD_OFFSETS.map(|offset| (cells[offset / 8] >> (offset % 8 * 8)) as u32),
      byte48: cells[6] as u8,
    }))
  }

  pub(super) fn into_js<'js>(self, ctx: &Ctx<'js>) -> rquickjs::Result<Value<'js>> {
    let result = Object::new(ctx.clone())?;
    let handle = Kind::Opaque {
      name: "gamerHandle",
      cells: 2,
    };
    result.set("gamerHandle", marshal::from_cells(ctx, handle, &self.handle)?)?;
    result.set("displayName", self.display_name)?;
    let words = Object::new(ctx.clone())?;
    for (offset, value) in WORD_OFFSETS.into_iter().zip(self.words) {
      words.set(offset as u32, f64::from(value))?;
    }
    result.set("words", words)?;
    result.set("byte48", self.byte48)?;
    Ok(result.into_value())
  }
}
