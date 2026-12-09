#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum TaggedParameterKind {
  Type7 = 7,
  Type8 = 8,
  Type10 = 10,
  Type11 = 11,
  Type12 = 12,
  Type13 = 13,
  Type14 = 14,
  Type15 = 15,
}

// Build 1.0.2.1, 0x143C1F0D0 uses the DWORD at descriptor +0x18 to select the writer.
#[repr(C)]
struct Descriptor {
  prefix: [u64; 3],
  hash: u32,
}

struct Layout {
  kind: TaggedParameterKind,
  descriptor: Descriptor,
  words: usize,
}

impl Layout {
  const fn new(kind: TaggedParameterKind, hash: u32, bytes: usize) -> Self {
    Self {
      kind,
      descriptor: Descriptor { prefix: [0; 3], hash },
      words: bytes / 4,
    }
  }

  fn descriptor_cell(&self) -> u64 {
    &raw const self.descriptor as u64
  }
}

static LAYOUTS: [Layout; 8] = [
  Layout::new(TaggedParameterKind::Type7, 0xC72D_7977, 192),
  Layout::new(TaggedParameterKind::Type8, 0xF493_F93D, 48),
  Layout::new(TaggedParameterKind::Type10, 0xB32F_90B2, 192),
  Layout::new(TaggedParameterKind::Type11, 0xECEC_B1E5, 32),
  Layout::new(TaggedParameterKind::Type12, 0x66D0_D6AD, 80),
  Layout::new(TaggedParameterKind::Type13, 0x6971_7209, 192),
  Layout::new(TaggedParameterKind::Type14, 0x2AB6_B741, 64),
  Layout::new(TaggedParameterKind::Type15, 0xC53E_4672, 8),
];

impl TaggedParameterKind {
  pub fn from_code(code: u8) -> Option<Self> {
    LAYOUTS
      .iter()
      .find(|layout| layout.kind as u8 == code)
      .map(|layout| layout.kind)
  }

  fn layout(self) -> &'static Layout {
    LAYOUTS
      .iter()
      .find(|layout| layout.kind == self)
      .expect("each kind has a descriptor")
  }
}

/// Caller-owned storage for the selected VM record layout. The descriptor is immutable, and only the output payload
/// is written during the call.
#[repr(C, align(16))]
pub struct TaggedParameterRecord {
  padding: u64,
  cells: [u64; 25],
}

impl TaggedParameterRecord {
  pub fn new(kind: TaggedParameterKind) -> Self {
    let mut cells = [0; 25];
    cells[0] = kind.layout().descriptor_cell();
    Self { padding: 0, cells }
  }

  pub fn from_cells(cells: [u64; 25]) -> Option<Self> {
    layout_of_cell(cells[0])?;
    Some(Self { padding: 0, cells })
  }

  pub fn to_cells(&self) -> [u64; 25] {
    self.cells
  }

  pub fn kind(&self) -> TaggedParameterKind {
    self.layout().kind
  }

  fn layout(&self) -> &'static Layout {
    layout_of_cell(self.cells[0]).expect("the descriptor is set when the record is created")
  }

  /// The descriptor and alignment padding are omitted. The exact length is set by the selected layout.
  pub fn words(&self) -> impl Iterator<Item = u32> + '_ {
    let words = self.layout().words;
    self.cells[1..]
      .iter()
      .flat_map(|cell| [*cell as u32, (cell >> 32) as u32])
      .take(words)
  }

  pub(crate) fn reset_payload(&mut self) -> *mut u64 {
    self.cells[1..].fill(0);
    self.cells.as_mut_ptr()
  }
}

fn layout_of_cell(cell: u64) -> Option<&'static Layout> {
  LAYOUTS.iter().find(|layout| layout.descriptor_cell() == cell)
}
