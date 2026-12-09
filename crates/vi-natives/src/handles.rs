use crate::types::{Entity, Object, Ped, Pickup, Prop, Vehicle};

/// A type per type of the prototypes that the wrappers only carry, holding the cells as a command gave them.
macro_rules! opaque_types {
  ($($name:ident: $cells:literal,)+) => {$(
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct $name(pub [u64; $cells]);

    impl $name {
      /// All zero: for a reference, how a command says "none".
      pub fn is_null(self) -> bool {
        self.0 == [0; $cells]
      }
    }
  )+};
}
pub(crate) use opaque_types;

macro_rules! entities {
  ($($name:ident),+) => {$(
    impl From<$name> for Entity {
      fn from(handle: $name) -> Self {
        Self(handle.0)
      }
    }
  )+};
}

entities!(Ped, Vehicle, Object, Prop, Pickup);
