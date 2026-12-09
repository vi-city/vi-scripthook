//! A JavaScript animation record owns a host root for the lifetime of the class instance.

#![allow(unsafe_code)]

use rquickjs::{
  Class, Constructor, Ctx, Exception, Function, JsLifetime, Object, Value,
  class::{JsClass, Readable, Trace, Tracer},
  function::This,
};
use vi_core::animation_record::MAX_DWORDS;
use vi_natives::animation_record::{AnimationRecord, CREATE_ANIMATION_RECORD, Entry, create};

use super::animation::unsigned32;

pub(super) const SIGNATURE: &str = "(entries: readonly AnimationRecordEntry[]): AnimationRecord";

pub(super) fn handles(hash: u64) -> bool {
  hash == CREATE_ANIMATION_RECORD
}

struct Record(AnimationRecord);

// SAFETY: Record contains only a Rust-owned game-VM root and has no QuickJS references or lifetime parameters.
unsafe impl<'js> JsLifetime<'js> for Record {
  type Changed<'to> = Self;
}

impl<'js> Trace<'js> for Record {
  fn trace<'a>(&self, _tracer: Tracer<'a, 'js>) {}
}

impl<'js> JsClass<'js> for Record {
  const NAME: &'static str = "AnimationRecord";
  type Mutable = Readable;

  fn prototype(ctx: &Ctx<'js>) -> rquickjs::Result<Option<Object<'js>>> {
    let prototype = Object::new(ctx.clone())?;
    prototype.set("isValid", Function::new(ctx.clone(), is_valid)?)?;
    Ok(Some(prototype))
  }

  fn constructor(_ctx: &Ctx<'js>) -> rquickjs::Result<Option<Constructor<'js>>> {
    Ok(None)
  }
}

fn is_valid<'js>(This(record): This<Class<'js, Record>>) -> bool {
  record.borrow().0.is_valid()
}

pub(super) fn call<'js>(ctx: &Ctx<'js>, args: &[Value<'js>]) -> rquickjs::Result<Value<'js>> {
  let [entries] = args else {
    return Err(Exception::throw_type(ctx, "Expected one animation entry array"));
  };
  let array = entries
    .as_array()
    .ok_or_else(|| Exception::throw_type(ctx, "entries must be an array of AnimationRecordEntry"))?;
  let length = array.len();
  if length > MAX_DWORDS {
    return Err(Exception::throw_range(
      ctx,
      "entries exceed the game's animation record capacity",
    ));
  }
  let records = (0..length)
    .map(|index| {
      let entry = array.get::<Value<'js>>(index)?;
      let entry = entry
        .as_object()
        .ok_or_else(|| Exception::throw_type(ctx, "An animation entry must be an object"))?;
      parse(ctx, entry)
    })
    .collect::<rquickjs::Result<Vec<_>>>()?;
  let record = create(&records).map_err(|error| Exception::throw_message(ctx, &error.to_string()))?;
  Class::instance(ctx.clone(), Record(record)).map(|class| class.into_inner().into_value())
}

fn parse(ctx: &Ctx<'_>, object: &Object<'_>) -> rquickjs::Result<Entry> {
  let hash = |key| -> rquickjs::Result<u32> {
    unsigned32(&object.get::<_, Value<'_>>(key)?)
      .ok_or_else(|| Exception::throw_type(ctx, &format!("{key} must be an unsigned 32-bit integer")))
  };
  let kind = hash("kind")?;
  if kind > 4 {
    return Err(Exception::throw_range(ctx, "kind must be between 0 and 4"));
  }
  Ok(Entry {
    target_hash: hash("targetHash")?,
    parameter_hash: hash("parameterHash")?,
    kind: kind as u8,
  })
}
