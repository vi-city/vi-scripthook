use std::ffi::CStr;

use crate::{VmString, records::pair};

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
  cells: [u64; 6],
  nested: [Option<Nested<'a>>; 2],
}

// SET_TASK_SLOT_TARGET_FROM_DESCRIPTOR loads its vector at +0x20 with vmovdqa (build 1.0.2.1, 0x14450FEE0).
#[repr(C, align(16))]
pub struct InputRecordCells([u64; 6]);

impl InputRecordCells {
  pub fn as_ptr(&self) -> *const u64 {
    self.0.as_ptr()
  }
}

impl PreparedInputRecord<'_> {
  /// The returned cells refer to storage in this record. Keep it in place and alive through invocation.
  pub fn cells(&self) -> InputRecordCells {
    let mut cells = self.cells;
    for (cell, nested) in cells[1..3].iter_mut().zip(&self.nested) {
      if let Some(nested) = nested {
        *cell = match nested {
          Nested::Text(text) => text.as_cell(),
          Nested::Dwords(words) => words.as_ptr() as u64,
        };
      }
    }
    InputRecordCells(cells)
  }
}

impl PreparedInputRecord<'static> {
  pub(crate) const fn plain(cells: [u64; 6]) -> Self {
    Self {
      cells,
      nested: [None, None],
    }
  }
}

impl<T: AsRef<CStr>> InteractionActionSettings<T> {
  pub fn prepare(&self) -> PreparedInputRecord<'_> {
    // Build 1.0.2.1, 0x1436D0780 copies the text into the action and clears the borrowed pointer.
    let [dword0, dword4, dword8, dword_c] = self.fields;
    PreparedInputRecord {
      cells: [pair(dword0, dword4), pair(dword8, dword_c), 0, 0, 0, 0],
      nested: [
        None,
        self
          .text
          .as_ref()
          .map(|text| Nested::Text(VmString::new(text.as_ref()))),
      ],
    }
  }
}

fn vm_dwords(values: &[u32], limit: usize) -> Option<Nested<'static>> {
  let count = values.len().min(limit);
  if count == 0 {
    return None;
  }
  // Build 1.0.2.1, 0x144C1E360 and 0x144C1E3C0 read only count (+0x08) and inline DWORDs (+0x28).
  // Their event constructors copy the elements before submitting the event.
  let mut cells = vec![0; 5 + count.div_ceil(2)];
  cells[1] = count as u64;
  for (index, &value) in values[..count].iter().enumerate() {
    cells[5 + index / 2] |= u64::from(value) << (32 * (index % 2));
  }
  Some(Nested::Dwords(cells.into_boxed_slice()))
}

impl<A: AsRef<[u32]>> VehicleManagementEventData<A> {
  pub const LABEL_LIMIT: usize = 2;

  pub fn prepare(&self) -> PreparedInputRecord<'_> {
    PreparedInputRecord {
      cells: [
        pair(self.action_type, self.action_subtype),
        u64::from(self.vehicle_name),
        0,
        0,
        0,
        0,
      ],
      nested: [None, vm_dwords(self.vehicle_labels.as_ref(), Self::LABEL_LIMIT)],
    }
  }
}

impl<A: AsRef<[u32]>> UiStateEventData<A> {
  pub const OBJECT_LIMIT: usize = 64;

  pub fn prepare(&self) -> PreparedInputRecord<'_> {
    PreparedInputRecord {
      cells: [pair(self.ui_type, self.ui_subtype), 0, 0, self.navigation_id, 0, 0],
      nested: [
        vm_dwords(self.object_names.as_ref(), Self::OBJECT_LIMIT),
        vm_dwords(self.object_text_names.as_ref(), Self::OBJECT_LIMIT),
      ],
    }
  }
}
