//! `unsafe`: reads the outfit item array while the host's GC scope is active.

#![allow(unsafe_code)]

use rquickjs::{Array, Ctx, Exception, Object, Value};

use super::managed_output::{CopyError, copy_array};

const CATEGORY_NAMES: [&str; 4] = ["category8", "category12", "category16", "category20"];

pub(super) fn outfit_counters(ctx: &Ctx<'_>, parameter: &str, given: Option<&Value<'_>>) -> rquickjs::Result<[u32; 4]> {
  let Some(given) = given else { return Ok([0; 4]) };
  let object = given
    .as_object()
    .ok_or_else(|| Exception::throw_type(ctx, &format!("{parameter}: expected outfit counters or null")))?;
  let mut counters = [0; 4];
  for (slot, field) in counters.iter_mut().zip(CATEGORY_NAMES) {
    let value: Value<'_> = object.get(field)?;
    let count = value
      .as_number()
      .filter(|count| count.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(count))
      .ok_or_else(|| Exception::throw_type(ctx, &format!("{parameter}.{field}: expected a uint32")))?;
    *slot = count as u32;
  }
  Ok(counters)
}

pub(super) struct OutfitCounts {
  counters: [u32; 4],
  items: Vec<[u32; 2]>,
}

impl OutfitCounts {
  /// # Safety
  /// The nonzero array cell is the live output of the outfit-count native.
  pub(super) unsafe fn copy_from_vm([array, first, second]: [u64; 3]) -> Result<Self, CopyError> {
    // SAFETY: build 1.0.2.1 worker 0x143EB2840 writes 8-byte items of untraced type 0xACDBF465B568F414.
    let items = unsafe { copy_array(array as *const u8)? };
    Ok(Self {
      counters: [first as u32, (first >> 32) as u32, second as u32, (second >> 32) as u32],
      items,
    })
  }

  pub(super) fn into_js<'js>(self, ctx: &Ctx<'js>) -> rquickjs::Result<Value<'js>> {
    let record = Object::new(ctx.clone())?;
    for (name, count) in CATEGORY_NAMES.into_iter().zip(self.counters) {
      record.set(name, f64::from(count))?;
    }
    let items = Array::new(ctx.clone())?;
    for (index, [entry_id, word4]) in self.items.into_iter().enumerate() {
      let item = Object::new(ctx.clone())?;
      item.set("entryId", entry_id as i32)?;
      item.set("word4", f64::from(word4))?;
      items.set(index, item)?;
    }
    record.set("items", items)?;
    Ok(record.into_value())
  }
}
