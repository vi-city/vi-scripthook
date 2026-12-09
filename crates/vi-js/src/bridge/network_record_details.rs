use rquickjs::{BigInt, Ctx, Object, Value};
use vi_natives::NetworkRecordDetails as Layout;

use super::managed_output::CopyError;

pub(super) struct NetworkRecordDetails {
  record_id: u32,
  texts: [String; Layout::TEXT_COUNT],
  sale_end_date: i64,
  flags: [bool; 3],
}

impl NetworkRecordDetails {
  pub(super) fn copy(cells: &[u64; 16], texts: [Option<String>; Layout::TEXT_COUNT]) -> Result<Self, CopyError> {
    let [Some(text8), Some(text16), Some(text24), Some(price), Some(base_price)] = texts else {
      return Err(CopyError::MissingNetworkRecordText);
    };
    Ok(Self {
      record_id: cells[0] as u32,
      texts: [text8, text16, text24, price, base_price],
      sale_end_date: cells[6] as i64,
      flags: [0, 8, 16].map(|shift| (cells[7] >> shift) as u8 != 0),
    })
  }

  pub(super) fn into_js<'js>(self, ctx: &Ctx<'js>) -> rquickjs::Result<Value<'js>> {
    let result = Object::new(ctx.clone())?;
    result.set("recordId", f64::from(self.record_id))?;
    for (name, text) in ["text8", "text16", "text24", "formattedPrice", "formattedBasePrice"]
      .into_iter()
      .zip(self.texts)
    {
      result.set(name, text)?;
    }
    result.set("saleEndDate", BigInt::from_i64(ctx.clone(), self.sale_end_date)?)?;
    let [in_collection, has_product_id, special_record] = self.flags;
    result.set("inUserCollection", in_collection)?;
    result.set("hasProductId", has_product_id)?;
    result.set("specialRecord", special_record)?;
    Ok(result.into_value())
  }
}
