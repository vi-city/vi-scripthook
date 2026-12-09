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
