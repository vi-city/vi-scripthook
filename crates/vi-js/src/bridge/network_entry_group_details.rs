//! `unsafe`: reads scalar fields of rooted network group items before the managed output scope closes.

#![allow(unsafe_code)]

use rquickjs::{Array, BigInt, Ctx, Object, Value};
use vi_natives::{NetworkEntryGroupDetails as Layout, NetworkGroupText, signature::Value as Kind};

use super::managed_output::{CopyError, field};
use crate::marshal;

const WORD_OFFSETS: [usize; 13] = [80, 84, 88, 92, 96, 100, 104, 108, 112, 116, 120, 124, 128];

pub(super) struct NetworkEntryGroupDetails {
  id: [u64; 2],
  primary_text: Option<[String; Layout::TEXT_COUNT]>,
  hashes64: [u64; 2],
  hashes32: [u32; 2],
  items: Vec<GroupItem>,
  words: [u32; WORD_OFFSETS.len()],
  byte132: u8,
}

impl NetworkEntryGroupDetails {
  /// # Safety
  /// The cells contain a successful group result and the host keeps its VM array live.
  pub(super) unsafe fn copy_from_vm(
    cells: &[u64; Layout::CELL_COUNT],
    text: NetworkGroupText,
  ) -> Result<Self, CopyError> {
    let primary_text = match text.primary {
      [Some(a), Some(b), Some(c), Some(d)] => Some([a, b, c, d]),
      [None, None, None, None] if cells[2..6].iter().all(|&cell| cell == 0) => None,
      _ => return Err(CopyError::MissingNetworkGroupText),
    };
    // SAFETY: the serializer publishes the live array in cell 9 and the host keeps the scope open.
    let items = unsafe { GroupItem::copy_from_vm(cells[9] as *const u8, text.items) }?;
    let dword = |offset: usize| (cells[offset / 8] >> (offset % 8 * 8)) as u32;
    Ok(Self {
      id: [cells[0], cells[1]],
      primary_text,
      hashes64: [cells[6], cells[7]],
      hashes32: [dword(64), dword(68)],
      items,
      words: WORD_OFFSETS.map(dword),
      byte132: (cells[16] >> 32) as u8,
    })
  }

  pub(super) fn into_js<'js>(self, ctx: &Ctx<'js>) -> rquickjs::Result<Value<'js>> {
    let result = Object::new(ctx.clone())?;
    let id = Kind::Opaque {
      name: "guid128",
      cells: 2,
    };
    result.set("entryId", marshal::from_cells(ctx, id, &self.id)?)?;
    if let Some(texts) = self.primary_text {
      let primary = Array::new(ctx.clone())?;
      for (index, text) in texts.into_iter().enumerate() {
        primary.set(index, text)?;
      }
      result.set("primaryText", primary)?;
    } else {
      result.set("primaryText", Value::new_null(ctx.clone()))?;
    }
    for (offset, hash) in [48, 56].into_iter().zip(self.hashes64) {
      result.set(format!("hash{offset}"), BigInt::from_u64(ctx.clone(), hash)?)?;
    }
    result.set("hash64", f64::from(self.hashes32[0]))?;
    result.set("hash68", f64::from(self.hashes32[1]))?;
    let items = Array::new(ctx.clone())?;
    for (index, item) in self.items.into_iter().enumerate() {
      items.set(index, item.into_js(ctx)?)?;
    }
    result.set("items", items)?;
    let words = Object::new(ctx.clone())?;
    for (offset, value) in WORD_OFFSETS.into_iter().zip(self.words) {
      words.set(offset as u32, f64::from(value))?;
    }
    result.set("words", words)?;
    result.set("byte132", self.byte132)?;
    Ok(result.into_value())
  }
}

struct GroupItem {
  metadata: u64,
  text: String,
  value16: u64,
}

impl GroupItem {
  /// # Safety
  /// A nonnull array is live and uses the verified 24-byte element layout.
  unsafe fn copy_from_vm(array: *const u8, texts: [Option<String>; Layout::MAX_ITEMS]) -> Result<Vec<Self>, CopyError> {
    let expected = texts.iter().flatten().count();
    if array.is_null() {
      return if expected == 0 {
        Ok(Vec::new())
      } else {
        Err(CopyError::InvalidArray)
      };
    }
    // SAFETY: the VM initializer 0x1451A4400 writes the array's header at these offsets.
    let (count, capacity, stride, gc): (u32, u32, u32, u64) =
      unsafe { (field(array, 8), field(array, 12), field(array, 16), field(array, 24)) };
    if count > capacity || count as usize != expected || stride != 24 || gc != 0x201B {
      return Err(CopyError::InvalidArray);
    }
    let mut items = Vec::new();
    items.try_reserve_exact(expected).map_err(|_| CopyError::Allocation)?;
    for (index, text) in texts.into_iter().flatten().enumerate() {
      // SAFETY: 0x144C1ACD0 writes the bounded array with scalars on either side of the traced slot.
      let (metadata, value16) = unsafe {
        let item = array.add(40 + index * 24);
        (field(item, 0), field(item, 16))
      };
      items.push(Self {
        metadata,
        text,
        value16,
      });
    }
    Ok(items)
  }

  fn into_js<'js>(self, ctx: &Ctx<'js>) -> rquickjs::Result<Value<'js>> {
    let item = Object::new(ctx.clone())?;
    item.set("key", f64::from(self.metadata as u32))?;
    item.set("kind", f64::from((self.metadata >> 32) as u32))?;
    item.set("text", self.text)?;
    item.set("value16", BigInt::from_u64(ctx.clone(), self.value16)?)?;
    Ok(item.into_value())
  }
}
