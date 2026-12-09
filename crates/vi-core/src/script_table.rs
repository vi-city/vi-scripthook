//! Bounds for the columnar pages read by COPY_SCRIPT_TABLE_ENTRY, build 1.0.2.1.

use std::ops::Range;

use crate::{pe::ImageView, vm::verified_rva};

pub const PAGE_BYTES: usize = 0x4000;
const ATTRIBUTES: usize = 0x40;
const PAGE_MASK: u16 = 0x7FFF;

/// The outer page, slot, and generations encoded in the table key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableKey(u64);

impl TableKey {
  pub fn from_cell(cell: u64) -> Option<Self> {
    let generation = ((cell >> 32) as u16) <= u16::from(u8::MAX);
    // The build's pool helper 0x140117500 supports selector zero. Page 0x7FFF is its sentinel.
    (cell != 0 && (cell as u16) < PAGE_MASK && generation && cell >> 48 <= u64::from(PAGE_MASK)).then_some(Self(cell))
  }

  pub fn page(self) -> u16 {
    self.0 as u16
  }

  /// The external allocator stores a live bit and the page's 15-bit generation.
  pub fn matches_page_flags(self, flags: u16) -> bool {
    flags & 1 != 0 && flags >> 1 == (self.0 >> 48) as u16
  }

  /// Resolve the packed outer row to the page and row that own its component data.
  pub fn location(self, page: &[u8; PAGE_BYTES]) -> Option<RowLocation> {
    let layout = Page::read(page)?;
    let slot = ((self.0 >> 16) as u16) as usize;
    let index = layout.packed_row(slot)?;
    if index as u8 != (self.0 >> 32) as u8 {
      return None;
    }
    let row = (index >> 20) as usize;
    let links = layout.attribute(0)?;
    let stride = layout.stride(0, links)?;
    if row >= layout.rows || stride < 4 {
      return None;
    }
    let at = layout.row(0, links, row, stride)?.start;
    let page_id = word(page, at)?;
    (page_id < PAGE_MASK).then_some(RowLocation {
      page: page_id,
      row: word(page, at + 2)?,
    })
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowLocation {
  pub page: u16,
  pub row: u16,
}

/// A live serializer registration's column ID and element width.
#[derive(Clone, Copy)]
pub struct Column {
  pub id: u16,
  pub stride: u16,
}

impl RowLocation {
  /// Sparse groups have a per-row mask; dense groups have every component in the page header.
  pub fn present(self, page: &[u8; PAGE_BYTES], component: u16, mask: Option<Column>) -> bool {
    self.component_present(page, component, mask).unwrap_or(false)
  }

  fn component_present(self, page: &[u8; PAGE_BYTES], component: u16, mask: Option<Column>) -> Option<bool> {
    if page[0x30] != 1 {
      return Some(true);
    }
    // 0x1444B5900 expands the per-row mask's bits into IDs from the leaf page's column table.
    let mask = mask?;
    let layout = Page::read(page)?;
    let (column, _) = layout.find(component)?;
    let bit = 1_u64.checked_shl(u32::try_from(column).ok()?)?;
    let range = self.entry(page, mask.id, mask.stride, 0, 8)?;
    let bits = u64::from_le_bytes(page.get(range)?.try_into().ok()?);
    Some(bits & bit != 0)
  }

  /// The bytes of this element in its component column. The registry stride must agree with the
  /// page's declared width. Reflection determines the copied byte count, which can omit padding.
  pub fn entry(
    self,
    page: &[u8; PAGE_BYTES],
    component: u16,
    stride: u16,
    index: u32,
    bytes: u16,
  ) -> Option<Range<usize>> {
    let layout = Page::read(page)?;
    let (column, attribute) = layout.find(component)?;
    // 0x14448AF3E maps the linked row slot through the leaf's own packed row table.
    let physical = (layout.packed_row(usize::from(self.row))? >> 20) as usize;
    let width = usize::from(stride);
    let bytes = usize::from(bytes);
    if width != attribute.width || !(1..=width).contains(&bytes) {
      return None;
    }
    let extent = layout.stride(column, attribute)?;
    let row = layout.row(column, attribute, physical, extent)?;
    let start = (index as usize).checked_mul(width)?.checked_add(row.start)?;
    let end = start.checked_add(bytes)?;
    (end <= row.end).then_some(start..end)
  }
}

#[derive(Clone, Copy)]
struct Attribute {
  id: u16,
  width: usize,
  start: usize,
}

struct Page<'a> {
  bytes: &'a [u8; PAGE_BYTES],
  row_table: usize,
  rows: usize,
  columns: usize,
  multiplier: usize,
  scalar_columns: usize,
}

impl<'a> Page<'a> {
  fn read(bytes: &'a [u8; PAGE_BYTES]) -> Option<Self> {
    let row_table = usize::from(word(bytes, 0)?);
    let rows = usize::from(word(bytes, 8)?);
    let columns = usize::from(word(bytes, 0x0C)?);
    let multiplier = usize::from(word(bytes, 0x0E)?);
    let scalar_columns = usize::from(word(bytes, 0x10)? & PAGE_MASK);
    // 0x141BD53C9 places the row table after the attribute words. Column blocks follow all rows.
    (columns != 0
      && scalar_columns <= columns
      && rows != 0
      && row_table >= ATTRIBUTES + 4 * columns
      && row_table + 4 * rows <= PAGE_BYTES)
      .then_some(Self {
        bytes,
        row_table,
        rows,
        columns,
        multiplier,
        scalar_columns,
      })
  }

  fn packed_row(&self, slot: usize) -> Option<u32> {
    (slot < self.rows).then_some(())?;
    dword(self.bytes, self.row_table + 4 * slot)
  }

  fn find(&self, id: u16) -> Option<(usize, Attribute)> {
    (0..self.columns)
      .filter_map(|column| Some((column, self.attribute(column)?)))
      .find(|(_, attribute)| attribute.id == id)
  }

  fn attribute(&self, column: usize) -> Option<Attribute> {
    let packed = dword(self.bytes, ATTRIBUTES + 4 * column)?;
    let start = ((packed >> 24) as usize) << 6;
    (start >= self.row_table + 4 * self.rows).then_some(Attribute {
      id: (packed & 0xFFF) as u16,
      width: ((packed >> 12) & 0xFFF) as usize,
      start,
    })
  }

  fn stride(&self, column: usize, attribute: Attribute) -> Option<usize> {
    let multiplier = if column < self.scalar_columns {
      1
    } else {
      self.multiplier
    };
    let stride = attribute.width.checked_mul(multiplier)?;
    (stride != 0).then_some(stride)
  }

  fn row(&self, column: usize, attribute: Attribute, row: usize, stride: usize) -> Option<Range<usize>> {
    let end = attribute.start.checked_add(self.rows.checked_mul(stride)?)?;
    let limit = if column + 1 < self.columns {
      self.attribute(column + 1)?.start
    } else {
      PAGE_BYTES
    };
    if row >= self.rows || end > limit {
      return None;
    }
    let start = attribute.start + row * stride;
    Some(start..start + stride)
  }
}

fn word(page: &[u8; PAGE_BYTES], at: usize) -> Option<u16> {
  Some(u16::from_le_bytes(page.get(at..at + 2)?.try_into().ok()?))
}

fn dword(page: &[u8; PAGE_BYTES], at: usize) -> Option<u32> {
  Some(u32::from_le_bytes(page.get(at..at + 4)?.try_into().ok()?))
}

pub struct TableRvas {
  pub pool: u32,
  pub serializer: u32,
  pub component_by_hash: u32,
  pub copy: u32,
  pub copy_if_available: u32,
}

const PAGE_LAYOUT_CODE: &[(u32, &str)] = &[
  (0x0011_7500, "84 C9 74 04 CC 31 C0 C3 48 8D 05 D9 05 CE 09 C3"),
  (
    0x0011_7556,
    "48 8B 79 18 48 89 CE 48 85 FF 74 0D 48 8B 07 48 89 46 18 48 8B 46 08 EB 15 0F B7 7E 02 8D 47 01 C1 E7 0E 66 89 46 02 48 8B 46 08",
  ),
  (
    0x0011_7593,
    "48 8B 4E 10 0F B7 C0 41 B8 01 00 00 00 0F B7 14 41 83 CA 01 83 C2 02 66 83 FA FE 44 0F 42 C2 66 44 89 04 41",
  ),
  (
    0x01BD_51E9,
    "48 8B 7C 24 20 48 89 F8 48 C1 E0 05 4C 89 AC 06 40 88 00 00",
  ),
  (
    0x01BD_5233,
    "4A 89 9C 3E 28 88 00 00 E8 10 D1 1C 03 66 42 89 84 3E 30 88 00 00 66 42 89 AC 3E 32 88 00 00 4E 89 B4 3E 38 88 00 00 4E 89 AC 3E 40 88 00 00",
  ),
  (
    0x01BD_5406,
    "66 45 89 4C 24 08 66 41 89 4C 24 0A 66 45 89 6C 24 0C 66 41 89 6C 24 0E B9 00 80 FF FF 41 23 4C 24 10 09 D9",
  ),
  (
    0x01BD_54C8,
    "46 0F B7 6C A7 02 89 EE 42 0F B7 2C A7 4C 89 F9 48 89 FB 44 89 CF 48 C1 E9 06 45 89 EE 81 E5 FF 0F 00 00 41 C1 E6 0C E8 AC FC A3 FE 0F B6 C0 41 81 E6 00 F0 FF 00",
  ),
  (
    0x01BD_5519,
    "4C 3B 64 24 58 46 89 34 A0 89 F0 0F 42 C1 49 FF C4 41 0F AF C1 0F B7 C0 41 0F AF C5",
  ),
  (
    0x0448_AE81,
    "43 0F B7 14 34 47 0F B7 44 34 10 B9 01 00 00 00 41 F7 C0 FF 7F 00 00 75 05 41 0F B7 4F 0E C1 EF 10",
  ),
  (
    0x0448_AEAD,
    "44 0F B7 FB 42 8B 04 02 44 0F AF F9 C1 E8 14 44 0F AF F8 43 0F B7 3C 37",
  ),
  (
    0x0448_AF10,
    "0F B7 53 10 0F B7 C0 43 0F B7 7C 37 02 44 0F B7 33 BD 01 00 00 00 8B 4C 83 40 81 E2 FF 7F 00 00 66 39 C2 77 04 0F B7 6B 0E",
  ),
  (
    0x0448_AF39,
    "C1 E9 12 83 E1 C0 E8 AC BF 92 00 49 01 DE 0F B7 C8 C1 EE 10 41 8B 04 BE 0F AF F5 48 01 D9 C1 E8 14 0F AF C6 48 01 C8",
  ),
  (
    0x044B_57BA,
    "81 E1 FF 7F 00 00 0F B7 04 48 A8 01 74 47 48 89 F1 D1 E8 48 C1 E9 30 66 39 C8",
  ),
  (0x044B_57FA, "0F B7 04 01 0F B7 CF 48 8D 04 B0 0F B6 04 10 39 C8"),
  (
    0x03CD_B935,
    "48 8B 90 30 B0 00 00 48 8D 4C 24 50 49 89 F8 E8 B7 9F 7D 00",
  ),
  (
    0x044B_59EF,
    "48 8B 83 90 88 00 00 48 89 F9 8B 50 08 E8 2F 54 FD FF 48 8B 00 48 85 C0 74 6A",
  ),
  (
    0x03CD_BA99,
    "E8 92 F3 7A 00 0F B7 4B 0A 48 63 D7 45 0F B7 47 70 48 0F AF D1 48 89 F1 48 01 C2",
  ),
];

/// Verify the page allocator and builder, column lookup and copy stride, and the serializer's
/// component registration. A registration holds both the packed column ID and stride at +8
/// and the VM type descriptor supplied to 0x141BD51B0 at +0x18.
pub fn routines(image: &ImageView<'_>) -> Option<TableRvas> {
  for &(rva, body) in PAGE_LAYOUT_CODE {
    verified_rva(image, rva, body)?;
  }
  let serializer = verified_rva(
    image,
    0x0152_9660,
    "65 48 8B 04 25 58 00 00 00 48 8B 00 48 8B 80 D0 11 00 00 C3",
  )?;
  let component_by_hash = verified_rva(
    image,
    0x0152_94B0,
    "56 57 48 83 EC 28 48 8D 7C 24 20 48 89 CE 48 83 C1 10 49 89 F8 E8 26 00 00 00 48 8B 0F 48 C1 E1 05 48 8D 94 0E 28 88 00 00",
  )?;
  let copy = verified_rva(
    image,
    0x03CD_5650,
    "56 48 83 EC 40 83 79 10 00 48 89 CE 0F 88 AA 00 00 00 48 8D 0D 77 EE DF 06 E8 D2 F4 32 FC 48 8B 16",
  )?;
  let copy_if_available = verified_rva(
    image,
    0x03CD_9870,
    "56 48 83 EC 40 83 79 10 00 48 89 CE 0F 88 B4 00 00 00 48 8D 0D 57 AC DF 06 E8 B2 B2 32 FC 48 8B 16",
  )?;
  Some(TableRvas {
    pool: 0x09DF_7AE8,
    serializer,
    component_by_hash,
    copy,
    copy_if_available,
  })
}
