//! Which types of the prototypes are another of them with more known of it: a ped is an entity, so a value of the
//! one is passed wherever the other is taken.

use std::{collections::HashMap, fmt};

use crate::{kind, layout::Layouts};

#[derive(Debug, PartialEq, Eq)]
pub struct FamilyError {
  pub ty: String,
  pub problem: &'static str,
}

impl fmt::Display for FamilyError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "the type `{}` {}", self.ty, self.problem)
  }
}

impl std::error::Error for FamilyError {}

/// The type each type extends, by the names the generator's table has them under.
#[derive(Default)]
pub struct Families(HashMap<&'static str, &'static str>);

impl Families {
  /// `pairs` are a type and the type it extends. Both are types the wrappers only carry, of the same size: a value
  /// of the one is then the other's cells as they are.
  pub fn new(pairs: &[(String, String)], layouts: &Layouts) -> Result<Self, FamilyError> {
    let fail = |ty: &str, problem| FamilyError {
      ty: ty.to_owned(),
      problem,
    };
    let carried = |ty: &str| {
      let layout = layouts
        .get(ty)
        .ok_or_else(|| fail(ty, "is not in the generator's table"))?;
      kind::opaque(layout).ok_or_else(|| fail(ty, "is passed as a value of its own, and cannot extend or be extended"))
    };
    let mut families = Self::default();
    for (ty, extended) in pairs {
      let ((ty, cells), (extended, extended_cells)) = (carried(ty)?, carried(extended)?);
      if cells != extended_cells {
        return Err(fail(ty, "is of another size than the type it extends"));
      }
      if families.0.insert(ty, extended).is_some() {
        return Err(fail(ty, "extends two types"));
      }
    }
    let pairs = families.pairs();
    match pairs
      .iter()
      .map(|(ty, _)| ty)
      .find(|ty| families.ancestors(ty).contains(ty))
    {
      Some(ty) => Err(fail(ty, "extends itself")),
      None => Ok(families),
    }
  }

  /// The types `ty` extends, the nearest first. A type in a circle of types meets itself among them.
  pub fn ancestors(&self, ty: &str) -> Vec<&'static str> {
    let mut ancestors = Vec::new();
    let mut next = self.0.get(ty);
    while let Some(&extended) = next {
      if ancestors.contains(&extended) {
        break;
      }
      ancestors.push(extended);
      next = self.0.get(extended);
    }
    ancestors
  }

  /// Whether another type extends `ty`: a parameter of it then takes any of them.
  pub fn is_extended(&self, ty: &str) -> bool {
    self.0.values().any(|extended| *extended == ty)
  }

  /// Every type that extends one, with the type it extends, by name.
  pub fn pairs(&self) -> Vec<(&'static str, &'static str)> {
    let mut pairs: Vec<_> = self.0.iter().map(|(ty, extended)| (*ty, *extended)).collect();
    pairs.sort_unstable();
    pairs
  }
}
