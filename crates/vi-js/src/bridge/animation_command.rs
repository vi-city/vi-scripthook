//! The source and command classes contain owned VM roots. JavaScript cannot forge either class.

#![allow(unsafe_code)]

use rquickjs::{
  Class, Constructor, Ctx, Exception, FromJs, Function, JsLifetime, Object, Value,
  class::{JsClass, Readable, Trace, Tracer},
  function::This,
};
use vi_natives::animation_command::{
  AnimationCommand, AnimationCommandSource, CREATE_DIRECTION, CREATE_EXTENDED, CREATE_SOURCE, DirectionCommand,
  ExtendedControls, SourceSetting, create_source, is_scalar_slot,
};

use super::animation::{float32, signed32, unsigned32, wide_flags};
use crate::marshal;

const INPUTS: &str = "mode: number, source: AnimationCommandSource, firstKey: number, secondKey: number, blend: number, firstOption: number, secondOption: number, thirdOption: number, firstDirection: Vector3Like, secondDirection: Vector3Like";
const EXTENDED: &str = ", firstValue: number, secondValue: number, flags: number, fourthOption: number, firstPair: bigint | number, secondPair: bigint | number, thirdPair: bigint | number";

pub(super) fn signature(hash: u64) -> Option<String> {
  match hash {
    CREATE_SOURCE => Some("(settings?: readonly AnimationCommandSourceSetting[]): AnimationCommandSource".to_owned()),
    CREATE_DIRECTION => Some(format!("({INPUTS}, enabled: boolean): AnimationCommand")),
    CREATE_EXTENDED => Some(format!("({INPUTS}{EXTENDED}, enabled: boolean): AnimationCommand")),
    _ => None,
  }
}

pub(super) fn handles(hash: u64) -> bool {
  matches!(hash, CREATE_SOURCE | CREATE_DIRECTION | CREATE_EXTENDED)
}

trait GameObject {
  const NAME: &'static str;
  fn is_valid(&self) -> bool;
}

impl GameObject for AnimationCommandSource {
  const NAME: &'static str = "AnimationCommandSource";

  fn is_valid(&self) -> bool {
    Self::is_valid(self)
  }
}

impl GameObject for AnimationCommand {
  const NAME: &'static str = "AnimationCommand";

  fn is_valid(&self) -> bool {
    Self::is_valid(self)
  }
}

struct Root<T>(T);

// SAFETY: both instantiations own Rust game-VM roots, which hold no handles to QuickJS values.
unsafe impl<'js, T: GameObject + 'static> JsLifetime<'js> for Root<T> {
  type Changed<'to> = Self;
}

impl<'js, T: GameObject> Trace<'js> for Root<T> {
  fn trace<'a>(&self, _tracer: Tracer<'a, 'js>) {}
}

impl<'js, T: GameObject + 'static> JsClass<'js> for Root<T> {
  const NAME: &'static str = T::NAME;
  type Mutable = Readable;

  fn prototype(ctx: &Ctx<'js>) -> rquickjs::Result<Option<Object<'js>>> {
    let prototype = Object::new(ctx.clone())?;
    prototype.set(
      "isValid",
      Function::new(ctx.clone(), |This(object): This<Class<'js, Self>>| {
        object.borrow().0.is_valid()
      })?,
    )?;
    Ok(Some(prototype))
  }

  fn constructor(_ctx: &Ctx<'js>) -> rquickjs::Result<Option<Constructor<'js>>> {
    Ok(None)
  }
}

pub(super) fn call<'js>(ctx: &Ctx<'js>, hash: u64, args: &[Value<'js>]) -> rquickjs::Result<Value<'js>> {
  if hash == CREATE_SOURCE {
    return source(ctx, args);
  }
  let Some((enabled, args)) = args.split_last() else {
    return Err(Exception::throw_type(ctx, "Missing animation command arguments"));
  };
  let [
    mode,
    given,
    key1,
    key2,
    blend,
    opt1,
    opt2,
    opt3,
    dir1,
    dir2,
    remainder @ ..,
  ] = args
  else {
    return Err(Exception::throw_type(ctx, "Missing animation command arguments"));
  };
  let extended = match (hash, remainder) {
    (CREATE_DIRECTION, []) => None,
    (CREATE_EXTENDED, [first, second, flags, option, pair1, pair2, pair3]) => {
      let flags = word(ctx, flags, "flags")?;
      if flags > 31 {
        return Err(Exception::throw_range(ctx, "flags must be between 0 and 31"));
      }
      Some(ExtendedControls {
        values: [scalar(ctx, first, "firstValue")?, scalar(ctx, second, "secondValue")?],
        option: word(ctx, option, "fourthOption")?,
        flags: flags as u8,
        pairs: [
          pair(ctx, pair1, "firstPair")?,
          pair(ctx, pair2, "secondPair")?,
          pair(ctx, pair3, "thirdPair")?,
        ],
      })
    }
    _ => {
      return Err(Exception::throw_type(
        ctx,
        "Wrong number of animation command arguments",
      ));
    }
  };
  let given = Class::<Root<AnimationCommandSource>>::from_js(ctx, given.clone())
    .map_err(|_| Exception::throw_type(ctx, "source must be an AnimationCommandSource"))?;
  let mode = unsigned32(mode)
    .or_else(|| signed32(mode).map(|n| n as u32))
    .ok_or_else(|| Exception::throw_type(ctx, "mode must be a 32-bit integer"))?;
  let args = DirectionCommand {
    mode,
    keys: [word(ctx, key1, "firstKey")?, word(ctx, key2, "secondKey")?],
    blend: scalar(ctx, blend, "blend")?,
    options: [
      word(ctx, opt1, "firstOption")?,
      word(ctx, opt2, "secondOption")?,
      word(ctx, opt3, "thirdOption")?,
    ],
    directions: [
      marshal::read_vector3(ctx, "firstDirection", dir1)?,
      marshal::read_vector3(ctx, "secondDirection", dir2)?,
    ],
    enabled: enabled
      .as_bool()
      .ok_or_else(|| Exception::throw_type(ctx, "enabled must be a boolean"))?,
  };
  let result = given
    .borrow()
    .0
    .command(args, extended)
    .map_err(|error| Exception::throw_message(ctx, &error.to_string()))?;
  wrap(ctx, result)
}

fn source<'js>(ctx: &Ctx<'js>, args: &[Value<'js>]) -> rquickjs::Result<Value<'js>> {
  let mut settings = Vec::new();
  match args {
    [] => {}
    [settings] if settings.is_undefined() => {}
    [value] => {
      let array = value
        .as_array()
        .ok_or_else(|| Exception::throw_type(ctx, "settings must be an array of configuration entries"))?;
      settings
        .try_reserve_exact(array.len())
        .map_err(|_| Exception::throw_range(ctx, "Could not allocate animation command settings"))?;
      for index in 0..array.len() {
        let object: Object<'js> = array.get(index)?;
        settings.push(setting(ctx, &object)?);
      }
    }
    _ => {
      return Err(Exception::throw_type(
        ctx,
        "Expected one optional animation command settings array",
      ));
    }
  }
  let result = create_source(&settings).map_err(|error| Exception::throw_message(ctx, &error.to_string()))?;
  wrap(ctx, result)
}

fn setting<'js>(ctx: &Ctx<'js>, object: &Object<'js>) -> rquickjs::Result<SourceSetting> {
  let slot = word(ctx, &object.get("slot")?, "slot")?;
  let slot = u8::try_from(slot).map_err(|_| Exception::throw_range(ctx, "Unknown animation command source slot"))?;
  let value: Value<'js> = object.get("value")?;
  match slot {
    9 => {
      let pair = value
        .as_object()
        .ok_or_else(|| Exception::throw_type(ctx, "Slot 9 takes a Vector2Like"))?;
      let x = scalar(ctx, &pair.get("x")?, "value.x")?;
      let y = scalar(ctx, &pair.get("y")?, "value.y")?;
      Ok(SourceSetting::AngleFromDirection([x, y]))
    }
    32 => marshal::read_vector3(ctx, "value", &value).map(SourceSetting::Direction),
    slot if is_scalar_slot(slot) => Ok(SourceSetting::Scalar {
      slot,
      value: scalar(ctx, &value, "value")?,
    }),
    _ => Err(Exception::throw_range(ctx, "Unknown animation command source slot")),
  }
}

fn wrap<'js, T: GameObject + 'static>(ctx: &Ctx<'js>, root: T) -> rquickjs::Result<Value<'js>> {
  Class::instance(ctx.clone(), Root(root)).map(|class| class.into_inner().into_value())
}

fn scalar(ctx: &Ctx<'_>, value: &Value<'_>, name: &str) -> rquickjs::Result<f32> {
  float32(value).ok_or_else(|| Exception::throw_type(ctx, &format!("{name} must be a finite float32")))
}

fn word(ctx: &Ctx<'_>, value: &Value<'_>, name: &str) -> rquickjs::Result<u32> {
  unsigned32(value).ok_or_else(|| Exception::throw_type(ctx, &format!("{name} must be an unsigned 32-bit integer")))
}

fn pair(ctx: &Ctx<'_>, value: &Value<'_>, name: &str) -> rquickjs::Result<u64> {
  wide_flags(value).ok_or_else(|| Exception::throw_type(ctx, &format!("{name} must be a bigint or a safe integer")))
}
