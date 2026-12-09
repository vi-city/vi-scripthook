use rquickjs::{Ctx, Function, Value, function::Rest};
use vi_natives::NativeInfo;

use super::{animation_command, animation_component, animation_record, scoped_event, script_field, script_table};

pub(crate) fn signature(hash: u64) -> Option<String> {
  if animation_record::handles(hash) {
    return Some(animation_record::SIGNATURE.to_owned());
  }
  animation_command::signature(hash)
    .or_else(|| animation_component::signature(hash))
    .or_else(|| script_field::signature(hash))
    .or_else(|| script_table::signature(hash))
    .or_else(|| scoped_event::signature(hash))
}

pub(super) fn function<'js>(ctx: &Ctx<'js>, native: &'static NativeInfo) -> rquickjs::Result<Option<Function<'js>>> {
  let hash = native.hash;
  let func = if animation_record::handles(hash) {
    Function::new(ctx.clone(), |ctx: Ctx<'js>, args: Rest<Value<'js>>| {
      animation_record::call(&ctx, &args.0)
    })?
  } else if animation_command::handles(hash) {
    Function::new(ctx.clone(), move |ctx: Ctx<'js>, args: Rest<Value<'js>>| {
      animation_command::call(&ctx, hash, &args.0)
    })?
  } else if animation_component::handles(hash) {
    Function::new(ctx.clone(), move |ctx: Ctx<'js>, args: Rest<Value<'js>>| {
      animation_component::call(&ctx, hash, &args.0)
    })?
  } else if scoped_event::handles(hash) {
    Function::new(ctx.clone(), move |ctx: Ctx<'js>, args: Rest<Value<'js>>| {
      scoped_event::call(&ctx, hash, &args.0)
    })?
  } else if scoped_event::prepares_event_list(hash) {
    Function::new(ctx.clone(), move |ctx: Ctx<'js>, args: Rest<Value<'js>>| {
      scoped_event::prepare(&ctx, native, &args.0)
    })?
  } else if script_field::handles(hash) {
    Function::new(ctx.clone(), move |ctx: Ctx<'js>, args: Rest<Value<'js>>| {
      script_field::call(&ctx, hash, &args.0)
    })?
  } else if script_table::handles(hash) {
    Function::new(ctx.clone(), move |ctx: Ctx<'js>, args: Rest<Value<'js>>| {
      script_table::call(&ctx, hash, &args.0)
    })?
  } else {
    return Ok(None);
  };
  Ok(Some(func))
}
