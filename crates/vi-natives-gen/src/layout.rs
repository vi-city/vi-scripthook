use std::{collections::HashMap, fmt};

/// What vi-decompiler knows of each type its prototypes name. The prototypes carry the names only, so the table is
/// copied here, and a type it lacks stops the generation until it is copied too.
const TABLE: &str = include_str!("types.tsv");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
  pub name: &'static str,
  /// The cells a value takes when it is passed as it is.
  pub cells: u32,
  /// The bytes a handler reads or writes behind a reference to one, where that is known.
  pub reference_bytes: Option<u32>,
  /// The payload of a VM object carried in a single cell, excluding its header.
  pub managed_payload_bytes: Option<u32>,
  pub dwords: Option<u32>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct LayoutError {
  pub line: usize,
  pub problem: &'static str,
}

impl fmt::Display for LayoutError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "types.tsv, line {}: {}", self.line, self.problem)
  }
}

impl std::error::Error for LayoutError {}

pub struct Layouts(HashMap<&'static str, Layout>);

impl Layouts {
  pub fn load() -> Result<Self, LayoutError> {
    Self::parse(TABLE)
  }

  pub fn parse(table: &'static str) -> Result<Self, LayoutError> {
    let mut layouts = HashMap::new();
    for (index, row) in table.lines().enumerate() {
      if row.is_empty() || row.starts_with('#') {
        continue;
      }
      let layout = layout(row).map_err(|problem| LayoutError {
        line: index + 1,
        problem,
      })?;
      if layouts.insert(layout.name, layout).is_some() {
        return Err(LayoutError {
          line: index + 1,
          problem: "the type is in the table already",
        });
      }
    }
    Ok(Self(layouts))
  }

  pub fn get(&self, name: &str) -> Option<Layout> {
    self.0.get(name).copied()
  }

  /// Every type of the table, by name.
  pub fn all(&self) -> Vec<Layout> {
    let mut all: Vec<Layout> = self.0.values().copied().collect();
    all.sort_by_key(|layout| layout.name);
    all
  }
}

fn layout(row: &'static str) -> Result<Layout, &'static str> {
  let mut fields = row.split('\t');
  let mut field = |problem| fields.next().ok_or(problem);
  let name = field("has no name")?;
  let cells: u32 = field("has no cell count")?
    .parse()
    .map_err(|_| "has a cell count that is not a number")?;
  let reference_bytes: Option<u32> = match field("does not say how many bytes a reference points at")? {
    "-" => None,
    bytes => Some(bytes.parse().map_err(|_| "has a byte count that is not a number")?),
  };
  let identifier =
    name.starts_with(|first: char| first.is_ascii_lowercase()) && name.bytes().all(|byte| byte.is_ascii_alphanumeric());
  if !identifier {
    return Err("has a name that is not a word starting with a small letter");
  }
  // A value behind a reference is the value passed as it is, or the low bytes of it.
  if reference_bytes.is_some_and(|bytes| bytes > cells * 8) {
    return Err("has more bytes behind a reference than its cells hold");
  }
  let (dwords, managed_payload_bytes) = match fields.next() {
    None => (None, None),
    Some("dwords") => {
      let bytes = reference_bytes
        .filter(|bytes| *bytes > 0 && *bytes <= u32::from(u16::MAX) && bytes.is_multiple_of(4))
        .ok_or("a DWORD record needs a positive whole number of DWORDs")?;
      if bytes.div_ceil(8) != cells {
        return Err("a DWORD record must fit its declared cells exactly");
      }
      (Some(bytes / 4), None)
    }
    Some(field) if field.starts_with("managed:") => {
      let bytes = field["managed:".len()..]
        .parse::<u32>()
        .map_err(|_| "has a managed payload size that is not a number")?;
      if cells != 1 || reference_bytes.is_some() || bytes == 0 {
        return Err("a managed object needs one cell, a payload, and no separate reference size");
      }
      (None, Some(bytes))
    }
    Some(_) => return Err("has an unknown field layout"),
  };
  if fields.next().is_some() {
    return Err("has extra columns");
  }
  Ok(Layout {
    name,
    cells,
    reference_bytes,
    managed_payload_bytes,
    dwords,
  })
}
