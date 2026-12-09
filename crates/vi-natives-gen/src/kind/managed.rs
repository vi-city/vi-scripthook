use super::Access;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManagedRecord {
  CombatContext,
  VariantRegistry,
  OutfitCounts,
  GamerDetails,
  NetworkRecordDetails,
}

impl ManagedRecord {
  pub(super) fn from_name(name: &str) -> Option<Self> {
    Some(match name {
      "combatContextData" => Self::CombatContext,
      "variantRegistryArrays" => Self::VariantRegistry,
      "outfitCollectionCounts" => Self::OutfitCounts,
      "gamerDetails" => Self::GamerDetails,
      "networkRecordDetails" => Self::NetworkRecordDetails,
      _ => return None,
    })
  }

  pub(super) fn bytes(self) -> u32 {
    match self {
      Self::CombatContext => 128,
      Self::VariantRegistry | Self::OutfitCounts => 24,
      Self::GamerDetails => 56,
      Self::NetworkRecordDetails => 64,
    }
  }

  pub fn access(self) -> Access {
    match self {
      Self::CombatContext | Self::VariantRegistry | Self::GamerDetails | Self::NetworkRecordDetails => Access::Out,
      Self::OutfitCounts => Access::InOut,
    }
  }
}
