/// A type of the prototypes that is another of them with more known of it: a ped is an entity. A value of it turns
/// into one of the wider type with `into`, and a command that takes the wider type takes it as it is.
pub trait Subtype<Wider>: Into<Wider> {
  /// The value as one of this type. Nothing checks that it is one: a command given a vehicle for a ped does
  /// whatever its handler does with a handle that is not a ped's.
  fn assume(wider: Wider) -> Self;
}

/// A type per type of the prototypes that the wrappers only carry, holding the cells as a command gave them.
macro_rules! opaque_types {
  ($($(#[$attr:meta])* $name:ident: $cells:literal,)+) => {$(
    $(#[$attr])*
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

macro_rules! dword_records {
  ($($name:ident: $dwords:literal,)+) => {$(
    #[repr(transparent)]
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct $name(pub [u32; $dwords]);

    impl $name {
      pub fn from_cells(cells: [u64; usize::div_ceil($dwords, 2)]) -> Self {
        Self(std::array::from_fn(|index| (cells[index / 2] >> (32 * (index % 2))) as u32))
      }

      pub fn to_cells(self) -> [u64; usize::div_ceil($dwords, 2)] {
        let mut cells = [0; usize::div_ceil($dwords, 2)];
        for (index, word) in self.0.into_iter().enumerate() {
          cells[index / 2] |= u64::from(word) << (32 * (index % 2));
        }
        cells
      }
    }
  )+};
}
pub(crate) use dword_records;

/// Each type as every type it extends, with the same cells.
macro_rules! subtypes {
  ($($name:ident: $wider:ident,)+) => {$(
    impl From<$name> for $wider {
      fn from(value: $name) -> Self {
        Self(value.0)
      }
    }

    impl crate::Subtype<$wider> for $name {
      fn assume(wider: $wider) -> Self {
        Self(wider.0)
      }
    }
  )+};
}
pub(crate) use subtypes;
