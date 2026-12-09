use rquickjs::Object;
use vi_natives::{ScopedMarkerVariant, ScopedRecordOptions, ScopedRecordTarget};

use super::{
  packed_records::{float32, word_field},
  wrong,
};

fn float_field(record: &Object<'_>, field: &str) -> rquickjs::Result<f32> {
  float32(&record.get(field)?).ok_or_else(|| wrong(record.ctx(), field, "a finite float32 value"))
}

fn target(record: &Object<'_>) -> rquickjs::Result<ScopedRecordTarget> {
  parse_target(&record.get::<_, Object>("target")?)
}

pub(super) fn parse_target(record: &Object<'_>) -> rquickjs::Result<ScopedRecordTarget> {
  let kind: String = record.get("kind")?;
  let origin = u16::try_from(word_field(record, "origin")?)
    .map_err(|_| wrong(record.ctx(), "origin", "an unsigned 16-bit integer"))?;
  Ok(match kind.as_str() {
    "fraction" => ScopedRecordTarget::Fraction {
      value: float_field(record, "value")?,
      origin,
    },
    "distance" => ScopedRecordTarget::Distance {
      value: float_field(record, "value")?,
      origin,
    },
    "marker" => ScopedRecordTarget::Marker {
      key: word_field(record, "key")?,
      variant: match word_field(record, "variant")? {
        1 => ScopedMarkerVariant::First,
        2 => ScopedMarkerVariant::Second,
        _ => return Err(wrong(record.ctx(), "variant", "marker variant 1 or 2")),
      },
      origin,
    },
    _ => return Err(wrong(record.ctx(), "target.kind", "fraction, distance or marker")),
  })
}

pub(super) fn parse(record: &Object<'_>) -> rquickjs::Result<ScopedRecordOptions> {
  let kind: String = record.get("kind")?;
  let float = |field| float_field(record, field);
  Ok(match kind.as_str() {
    "clear" => ScopedRecordOptions::Clear,
    "set" => ScopedRecordOptions::Set(target(record)?),
    "moveTowards" => ScopedRecordOptions::MoveTowards {
      target: target(record)?,
      rate: float("rate")?,
    },
    "offsetRate" => ScopedRecordOptions::OffsetRate(float("rate")?),
    "mode4" => ScopedRecordOptions::Mode4 {
      float24: float("float24")?,
      float28: float("float28")?,
    },
    _ => {
      return Err(wrong(
        record.ctx(),
        "kind",
        "clear, set, moveTowards, offsetRate or mode4",
      ));
    }
  })
}
