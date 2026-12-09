use crate::{PreparedInputRecord, records::pair};

#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopedRecordSlot {
  First = 0,
  Second = 1,
}

#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopedMarkerVariant {
  First = 1,
  Second = 2,
}

pub enum ScopedRecordTarget {
  Fraction {
    value: f32,
    origin: u16,
  },
  Distance {
    value: f32,
    origin: u16,
  },
  Marker {
    key: u32,
    variant: ScopedMarkerVariant,
    origin: u16,
  },
}

pub enum ScopedRecordOptions {
  Clear,
  Set(ScopedRecordTarget),
  MoveTowards { target: ScopedRecordTarget, rate: f32 },
  OffsetRate(f32),
  Mode4 { float24: f32, float28: f32 },
}

impl ScopedRecordTarget {
  pub(crate) fn cells(&self) -> [u64; 3] {
    match *self {
      Self::Fraction { value, origin } => [pair(value.to_bits(), 1), 0, pair(1, u32::from(origin))],
      Self::Distance { value, origin } => [pair(value.to_bits(), 1), 0, pair(2, u32::from(origin))],
      Self::Marker { key, variant, origin } => [pair(0, 1), pair(key, variant as u32), pair(3, u32::from(origin))],
    }
  }
}

impl ScopedRecordOptions {
  pub fn prepare(&self) -> PreparedInputRecord<'static> {
    PreparedInputRecord::plain(self.cells())
  }

  pub(crate) fn cells(&self) -> [u64; 5] {
    // Build 1.0.2.1, 0x14447F6F0 decodes the value tag at +0x10 and the action tag at +0x20.
    let (tag, target, float24, float28) = match self {
      Self::Clear => return [0; 5],
      Self::Set(target) => (1, target.cells(), 0.0, 0.0),
      Self::MoveTowards { target, rate } => (2, target.cells(), 0.0, *rate),
      Self::OffsetRate(rate) => (3, [1 << 32, 0, 0], 0.0, *rate),
      Self::Mode4 { float24, float28 } => (4, [1 << 32, 0, 0], *float24, *float28),
    };
    let [first, marker, value_tag] = target;
    [
      first,
      marker,
      value_tag,
      pair(float24.to_bits(), float28.to_bits()),
      tag,
    ]
  }
}
