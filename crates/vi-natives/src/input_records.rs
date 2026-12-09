use std::ffi::CStr;

use crate::{VmString, records::pair};

const RECORD_CELLS: usize = 20;

pub struct InteractionActionSettings<T> {
  /// Four DWORDs at byte offsets 0, 4, 8 and 12.
  pub fields: [u32; 4],
  pub text: Option<T>,
}

pub struct VehicleManagementEventData<A> {
  pub action_type: u32,
  pub action_subtype: u32,
  pub vehicle_name: u32,
  pub vehicle_labels: A,
}

pub struct UiStateEventData<A> {
  pub ui_type: u32,
  pub ui_subtype: u32,
  pub object_names: A,
  pub object_text_names: A,
  pub navigation_id: u64,
}

enum Nested<'a> {
  Text(VmString<'a>),
  Dwords(Box<[u64]>),
}

pub struct PreparedInputRecord<'a> {
  cells: [u64; RECORD_CELLS],
  nested: [Option<(usize, Nested<'a>)>; 3],
}

// Task-slot and spatial requests include aligned vectors (build 1.0.2.1, 0x14450FEE0 and 0x141D5B2D0).
#[repr(C, align(16))]
pub struct InputRecordCells([u64; RECORD_CELLS]);

impl InputRecordCells {
  pub fn as_ptr(&self) -> *const u64 {
    self.0.as_ptr()
  }
}

impl PreparedInputRecord<'_> {
  /// The returned cells refer to storage in this record. Keep it in place and alive through invocation.
  pub fn cells(&self) -> InputRecordCells {
    let mut cells = self.cells;
    for (index, nested) in self.nested.iter().flatten() {
      cells[*index] = match nested {
        Nested::Text(text) => text.as_cell(),
        Nested::Dwords(words) => words.as_ptr() as u64,
      };
    }
    InputRecordCells(cells)
  }
}

impl PreparedInputRecord<'static> {
  pub(crate) fn plain<const N: usize>(prefix: [u64; N]) -> Self {
    let mut cells = [0; RECORD_CELLS];
    cells[..N].copy_from_slice(&prefix);
    Self {
      cells,
      nested: [None, None, None],
    }
  }

  pub(crate) fn with_dword_arrays(mut self, arrays: [(usize, &[u32], usize); 2]) -> Self {
    for (nested, (index, values, limit)) in self.nested.iter_mut().zip(arrays) {
      *nested = vm_dwords(values, limit).map(|array| (index, array));
    }
    self
  }

  pub(crate) fn with_text(self, texts: [(usize, Option<&CStr>); 3]) -> PreparedInputRecord<'_> {
    PreparedInputRecord {
      cells: self.cells,
      nested: texts.map(|(index, text)| text.map(|text| (index, Nested::Text(VmString::new(text))))),
    }
  }
}

impl<T: AsRef<CStr>> InteractionActionSettings<T> {
  pub fn prepare(&self) -> PreparedInputRecord<'_> {
    // Build 1.0.2.1, 0x1436D0780 copies the text into the action and clears the borrowed pointer.
    let [dword0, dword4, dword8, dword_c] = self.fields;
    PreparedInputRecord::plain([pair(dword0, dword4), pair(dword8, dword_c)]).with_text([
      (2, self.text.as_ref().map(AsRef::as_ref)),
      (0, None),
      (0, None),
    ])
  }
}

fn vm_dwords(values: &[u32], limit: usize) -> Option<Nested<'static>> {
  let count = values.len().min(limit);
  if count == 0 {
    return None;
  }
  // Build 1.0.2.1, 0x141A20F20 and 0x144A99500 use count (+0x08), stride (+0x10) and inline DWORDs (+0x28).
  // These spatial and event workers copy the data before queueing it.
  let mut cells = vec![0; 5 + count.div_ceil(2)];
  cells[1] = count as u64;
  cells[2] = size_of::<u32>() as u64;
  for (index, &value) in values[..count].iter().enumerate() {
    cells[5 + index / 2] |= u64::from(value) << (32 * (index % 2));
  }
  Some(Nested::Dwords(cells.into_boxed_slice()))
}

impl<A: AsRef<[u32]>> VehicleManagementEventData<A> {
  pub const LABEL_LIMIT: usize = 2;

  pub fn prepare(&self) -> PreparedInputRecord<'_> {
    PreparedInputRecord::plain([
      pair(self.action_type, self.action_subtype),
      u64::from(self.vehicle_name),
      0,
    ])
    .with_dword_arrays([(2, self.vehicle_labels.as_ref(), Self::LABEL_LIMIT), (0, &[], 0)])
  }
}

impl<A: AsRef<[u32]>> UiStateEventData<A> {
  pub const OBJECT_LIMIT: usize = 64;

  pub fn prepare(&self) -> PreparedInputRecord<'_> {
    PreparedInputRecord::plain([pair(self.ui_type, self.ui_subtype), 0, 0, self.navigation_id]).with_dword_arrays([
      (1, self.object_names.as_ref(), Self::OBJECT_LIMIT),
      (2, self.object_text_names.as_ref(), Self::OBJECT_LIMIT),
    ])
  }
}
