use std::ffi::CStr;

use crate::{
  VmString,
  hash32_array::{cells_for, pack_dwords},
  records::pair,
};

const RECORD_CELLS: usize = 28;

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
  Array(Box<[u64]>),
}

pub struct PreparedInputRecord<'a> {
  cells: [u64; RECORD_CELLS],
  start: usize,
  nested: [Option<(usize, Nested<'a>)>; 3],
}

// Task-slot and spatial requests include aligned vectors (build 1.0.2.1, 0x14450FEE0 and 0x141D5B2D0).
#[repr(C, align(16))]
pub struct InputRecordCells {
  cells: [u64; RECORD_CELLS],
  start: usize,
}

impl InputRecordCells {
  pub fn as_ptr(&self) -> *const u64 {
    self.cells.as_ptr().wrapping_add(self.start)
  }
}

impl PreparedInputRecord<'_> {
  /// The returned cells refer to storage in this record. Keep it in place and alive through invocation.
  pub fn cells(&self) -> InputRecordCells {
    let mut cells = self.cells;
    for (index, nested) in self.nested.iter().flatten() {
      cells[self.start + index] = match nested {
        Nested::Text(text) => text.as_cell(),
        Nested::Array(words) => words.as_ptr() as u64,
      };
    }
    InputRecordCells {
      cells,
      start: self.start,
    }
  }
}

impl PreparedInputRecord<'static> {
  pub(crate) fn plain<const N: usize>(prefix: [u64; N]) -> Self {
    Self::plain_at(prefix, 0)
  }

  pub(crate) fn plain_at<const N: usize>(prefix: [u64; N], start: usize) -> Self {
    let mut cells = [0; RECORD_CELLS];
    cells[start..start + N].copy_from_slice(&prefix);
    Self {
      cells,
      start,
      nested: [None, None, None],
    }
  }

  pub(crate) fn with_dword_arrays(self, arrays: [(usize, &[u32], usize); 2]) -> Self {
    self.with_arrays(arrays.map(|(index, values, limit)| (index, vm_dwords(values, limit))))
  }

  pub(crate) fn with_arrays(mut self, arrays: [(usize, Option<Box<[u64]>>); 2]) -> Self {
    for (nested, (index, array)) in self.nested.iter_mut().zip(arrays) {
      *nested = array.map(|array| (index, Nested::Array(array)));
    }
    self
  }

  pub(crate) fn with_text(self, texts: [(usize, Option<&CStr>); 3]) -> PreparedInputRecord<'_> {
    PreparedInputRecord {
      cells: self.cells,
      start: self.start,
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

fn vm_dwords(values: &[u32], limit: usize) -> Option<Box<[u64]>> {
  let count = values.len().min(limit);
  if count == 0 {
    return None;
  }
  // Build 1.0.2.1, 0x141A20F20 and 0x144A99500 use count (+0x08), stride (+0x10) and inline DWORDs (+0x28).
  // These spatial and event workers copy the data before queueing it.
  Some(pack_dwords(&values[..count], Vec::with_capacity(cells_for(count))))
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
