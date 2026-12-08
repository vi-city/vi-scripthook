use std::fmt;

use crate::catalog::{Patch, Pointee, Value};

// The catalog's evidence that a handler passes the whole 64-bit cell on, and that it unpacks a VM string into its
// characters.
const WIDE: &str = "wrapper:i64";
const UNPACKED_STRING: &str = "wrapper:string-unpack";

const WIDE_HANDLES: [&str; 5] = ["Entity", "Ped", "Vehicle", "Object", "Pickup"];
const SCALAR_HANDLES: [&str; 9] = [
  "AnimScene",
  "Blip",
  "Cam",
  "FireId",
  "Interior",
  "ItemSet",
  "Prompt",
  "ScrHandle",
  "Volume",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plain {
  Int { wide: bool },
  Float,
  Bool,
  Hash { wide: bool },
  Raw,
  Vector3,
  Handle(&'static str),
  Scalar(&'static str),
}

impl Plain {
  pub fn cells(self) -> u32 {
    match self {
      Plain::Vector3 | Plain::Handle(_) => 2,
      _ => 1,
    }
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Param {
  Plain(Plain),
  Text,
  Pointer {
    constant: bool,
  },
  /// A pointer the patches have checked.
  Out {
    pointee: Pointee,
    inout: bool,
  },
  /// A pointer whose pointee is only what the catalog declares: nobody has checked what the handler does with it.
  Declared(Pointee),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ret {
  Void,
  Plain(Plain),
}

#[derive(Debug, PartialEq, Eq)]
pub struct KindError {
  pub ty: String,
  pub cells: u32,
}

impl fmt::Display for KindError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(
      f,
      "the generator does not know the type `{}` in {} cell(s)",
      self.ty, self.cells
    )
  }
}

impl std::error::Error for KindError {}

fn unknown(value: &Value) -> KindError {
  KindError {
    ty: value.ty.clone(),
    cells: value.cells,
  }
}

fn plain(value: &Value) -> Option<Plain> {
  let wide = value.has_evidence(WIDE);
  let kind = match value.ty.as_str() {
    "int" => Plain::Int { wide },
    "float" => Plain::Float,
    "BOOL" => Plain::Bool,
    "Hash" => Plain::Hash { wide },
    "Any" => Plain::Raw,
    "Vector3" => Plain::Vector3,
    ty => {
      let named = |names: &[&'static str]| names.iter().copied().find(|&name| name == ty);
      named(&WIDE_HANDLES)
        .map(Plain::Handle)
        .or_else(|| named(&SCALAR_HANDLES).map(Plain::Scalar))?
    }
  };
  (kind.cells() == value.cells).then_some(kind)
}

pub fn param(value: &Value, patch: Option<&Patch>) -> Result<Param, KindError> {
  let is_pointer = value.ty.ends_with('*') && value.cells == 1;
  let is_string = value.ty == "const char*" && value.cells == 1;
  match patch {
    Some(&Patch::Out { pointee, inout }) if is_pointer && !is_string => Ok(Param::Out { pointee, inout }),
    Some(Patch::Text) if is_string => Ok(Param::Text),
    Some(Patch::Value { ty, .. }) if !is_pointer => {
      let retyped = Value {
        ty: ty.clone(),
        ..value.clone()
      };
      // The type the patch names must fill the cells the handler takes: those are counted, not guessed.
      plain(&retyped).map(Param::Plain).ok_or_else(|| unknown(&retyped))
    }
    // A patch for a parameter it does not fit is a mistake in the patches, not something to pass over.
    Some(_) => Err(unknown(value)),
    None if is_string && value.has_evidence(UNPACKED_STRING) => Ok(Param::Text),
    None if is_pointer => Ok(match declared_pointee(&value.ty) {
      Some(pointee) => Param::Declared(pointee),
      None => Param::Pointer {
        constant: value.ty.starts_with("const "),
      },
    }),
    None => plain(value).map(Param::Plain).ok_or_else(|| unknown(value)),
  }
}

fn declared_pointee(ty: &str) -> Option<Pointee> {
  match ty {
    "Vector3*" => Some(Pointee::Vector3),
    "float*" => Some(Pointee::Float),
    "int*" => Some(Pointee::Int),
    "Hash*" => Some(Pointee::Hash32),
    "BOOL*" => Some(Pointee::Bool32),
    _ => None,
  }
}

pub fn ret(value: &Value) -> Result<Ret, KindError> {
  if value.ty == "void" && value.cells == 0 {
    return Ok(Ret::Void);
  }
  plain(value).map(Ret::Plain).ok_or_else(|| unknown(value))
}
