//! What a command takes and returns, as data: for a host that passes values it only knows at run time, as a script
//! engine does. It mirrors what the generated wrappers do with the same values.

/// A value passed in cells as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Value {
  /// 32 bits, or the whole cell when `wide`.
  Int {
    wide: bool,
  },
  Float,
  Bool,
  Hash {
    wide: bool,
  },
  /// A cell whose meaning the catalog does not know.
  Raw,
  /// Two cells.
  Vector3,
  /// A reference of two cells; all zero names nothing.
  Entity,
  /// A handle of one cell.
  Handle,
}

impl Value {
  pub fn cells(self) -> usize {
    match self {
      Value::Vector3 | Value::Entity => 2,
      _ => 1,
    }
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pointee {
  /// Four floats: the handler writes 16 bytes.
  Vector3,
  Float,
  Int,
  Bool32,
  Bool8,
  Hash32,
  Hash64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
  Out,
  InOut,
  /// Nobody has checked what the handler does through the pointer: it may read, write, or write a whole vector.
  Unchecked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Param {
  Value(Value),
  /// A cell pointing at a [`crate::VmString`].
  Text,
  /// An address the catalog says nothing more about.
  Pointer,
  /// A cell pointing at a value of the pointee's kind.
  Reference {
    pointee: Pointee,
    access: Access,
  },
}
