use std::{fmt, sync::OnceLock};

pub use vi_core::script_field::{ActivityField, TooltipCard, UiListMode};

pub const SUBMIT_SCRIPT_FIELD_REFERENCE: u64 = 0x635B_9DBE_C306_DF1D;
pub const REGISTER_UI_DATA_PROVIDER: u64 = 0xA6F1_6282_0AC1_73A1;
pub const SUBMIT_UI_FIELD_REFERENCE: u64 = 0xBDA2_D65C_B47B_15BE;
pub const SUBMIT_UI_FIELD_REFERENCE_MODE_2: u64 = 0x3E9C_0A16_5D5D_2381;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubmitError {
  Unavailable,
  MissingProvider,
  UnsupportedProvider,
  MissingList,
  MissingSubscription,
  HandlesExhausted,
  QueueUnavailable,
}

impl fmt::Display for SubmitError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(match self {
      Self::Unavailable => "Script field notifications are unavailable on this script thread",
      Self::MissingProvider => "The UI data provider is no longer registered with the field sink",
      Self::UnsupportedProvider => "The registered provider has a different type than the selected field requires",
      Self::MissingList => "The selected tooltip card field has no live UI item list",
      Self::MissingSubscription => "The UI data provider field has no active subscription",
      Self::HandlesExhausted => "The VM cannot hold the field for submission",
      Self::QueueUnavailable => "The game did not accept the field notification",
    })
  }
}

impl std::error::Error for SubmitError {}

pub type SubmitActivityField = fn(u32, ActivityField) -> Result<(), SubmitError>;
pub type SubmitTooltipField = fn(u32, UiListMode, TooltipCard) -> Result<(), SubmitError>;

static SUBMIT: OnceLock<SubmitActivityField> = OnceLock::new();
static SUBMIT_TOOLTIP: OnceLock<SubmitTooltipField> = OnceLock::new();

pub fn set_submitter(submit: SubmitActivityField) -> Result<(), crate::InvokerAlreadySet> {
  SUBMIT.set(submit).map_err(|_| crate::InvokerAlreadySet)
}

pub fn submit_activity_field(provider_key: u32, field: ActivityField) -> Result<(), SubmitError> {
  SUBMIT.get().ok_or(SubmitError::Unavailable)?(provider_key, field)
}

pub fn set_tooltip_submitter(submit: SubmitTooltipField) -> Result<(), crate::InvokerAlreadySet> {
  SUBMIT_TOOLTIP.set(submit).map_err(|_| crate::InvokerAlreadySet)
}

pub fn submit_tooltip_field(provider_key: u32, mode: UiListMode, card: TooltipCard) -> Result<(), SubmitError> {
  SUBMIT_TOOLTIP.get().ok_or(SubmitError::Unavailable)?(provider_key, mode, card)
}
