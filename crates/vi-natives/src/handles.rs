use vi_core::call::EntityRef;

/// References of two cells. All zero names nothing, which is how a command says "none".
macro_rules! entity_handles {
  ($($name:ident),+) => {$(
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct $name(EntityRef);

    impl $name {
      pub fn from_cells(cells: [u64; 2]) -> Option<Self> {
        let reference = EntityRef(cells);
        (!reference.is_null()).then_some(Self(reference))
      }

      pub fn to_cells(self) -> [u64; 2] {
        self.0.0
      }
    }
  )+};
}

/// Handles of one cell, passed back exactly as a command returned them.
macro_rules! cell_handles {
  ($($name:ident),+) => {$(
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct $name(u64);

    impl $name {
      pub fn from_cell(cell: u64) -> Self {
        Self(cell)
      }

      pub fn to_cell(self) -> u64 {
        self.0
      }
    }
  )+};
}

macro_rules! entities {
  ($($name:ident),+) => {$(
    impl From<$name> for Entity {
      fn from(handle: $name) -> Self {
        Self(handle.0)
      }
    }
  )+};
}

entity_handles!(Entity, Ped, Vehicle, Object, Pickup);
entities!(Ped, Vehicle, Object);
cell_handles!(
  AnimScene, Blip, Cam, FireId, Interior, ItemSet, Prompt, ScrHandle, Volume
);
