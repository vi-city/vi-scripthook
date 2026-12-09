//! What a script reckons with: `Vector2`, `Vector3` and `Quaternion`, and `math`, the few functions of plain
//! numbers beside them. Written in JavaScript: a method is a few steps of the engine's own, where a call out to
//! Rust and back takes twice as long as the reckoning (measured: 0.4 µs for an `add` in the engine, 0.8 µs through
//! Rust).
//!
//! A command gives its vectors as these classes (`vector2`, `vector3`), and takes anything with the lanes. A value
//! of one that passes to another script is of that script's class there (`Class`).

mod declared;
mod quaternion;
mod vector;

pub use declared::DECLARED;
use rquickjs::{Ctx, Object, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
  Vector2,
  Vector3,
  Quaternion,
}

impl Class {
  /// Where the class's prototype is kept for the values made here, whatever a script does to `Vector3` itself.
  fn kept(self) -> &'static str {
    match self {
      Self::Vector2 => "__viVector2",
      Self::Vector3 => "__viVector3",
      Self::Quaternion => "__viQuaternion",
    }
  }

  fn prototype<'js>(self, ctx: &Ctx<'js>) -> rquickjs::Result<Object<'js>> {
    ctx.globals().get(self.kept())
  }

  /// The class `object` is of, if it is of one.
  pub fn of(object: &Object<'_>) -> Option<Self> {
    let prototype = object.get_prototype()?;
    [Self::Vector2, Self::Vector3, Self::Quaternion]
      .into_iter()
      .find(|class| class.prototype(object.ctx()).is_ok_and(|kept| kept == prototype))
  }

  /// An object of the class with no lanes yet, made without the constructor: the lanes are the caller's to set.
  pub fn bare<'js>(self, ctx: &Ctx<'js>) -> rquickjs::Result<Object<'js>> {
    let object = Object::new(ctx.clone())?;
    object.set_prototype(Some(&self.prototype(ctx)?))?;
    Ok(object)
  }
}

/// The angles are the game's (read from the running game, build 1.0.2.1): `wrapAngle` gives what
/// `NORMALIZE_ANGLE_RADIANS` gives, and `toWorld` with a heading what
/// `GET_OFFSET_FROM_COORD_AND_HEADING_IN_WORLD_COORDS` gives.
const SOURCE: &str = r#"
(() => {
  const { Vector2, Vector3, Quaternion } = globalThis;
  const TURN = 2 * Math.PI;
  const hidden = (name, value) => Object.defineProperty(globalThis, name, { value });
  hidden("__viVector2", Vector2.prototype);
  hidden("__viVector3", Vector3.prototype);
  hidden("__viQuaternion", Quaternion.prototype);
  const wrapAngle = (angle) => {
    const turned = angle % TURN;
    if (turned > Math.PI) return turned - TURN;
    return turned <= -Math.PI ? turned + TURN : turned;
  };
  // A rotation is a quaternion, or a heading: a turn about z.
  const turn = (rotation) =>
    typeof rotation === "number" ? Quaternion.fromHeading(rotation) : Quaternion.from(rotation);
  globalThis.math = Object.freeze({
    clamp: (value, least, most) => Math.min(Math.max(value, least), most),
    lerp: (from, to, t) => from + (to - from) * t,
    toRadians: (degrees) => (degrees * Math.PI) / 180,
    toDegrees: (radians) => (radians * 180) / Math.PI,
    wrapAngle,
    angleDifference: (from, to) => wrapAngle(to - from),
    moveTowards: (from, to, step) => (Math.abs(to - from) <= step ? to : from + Math.sign(to - from) * step),
    toWorld: (position, rotation, offset) => Vector3.from(position).add(turn(rotation).rotate(offset)),
    toLocal: (position, rotation, point) => turn(rotation).conjugate().rotate(Vector3.from(point).sub(position)),
  });
})();
"#;

pub fn install(ctx: &Ctx<'_>) -> rquickjs::Result<()> {
  ctx.eval::<(), _>(vector::SOURCE)?;
  ctx.eval::<(), _>(quaternion::SOURCE)?;
  ctx.eval(SOURCE)
}

/// A `Vector2` for a script, as a command gives one.
pub fn vector2<'js>(ctx: &Ctx<'js>, [x, y]: [f32; 2]) -> rquickjs::Result<Value<'js>> {
  made(ctx, Class::Vector2, &[("x", x), ("y", y)])
}

/// A `Vector3` for a script, as a command gives one.
pub fn vector3<'js>(ctx: &Ctx<'js>, [x, y, z]: [f32; 3]) -> rquickjs::Result<Value<'js>> {
  made(ctx, Class::Vector3, &[("x", x), ("y", y), ("z", z)])
}

fn made<'js>(ctx: &Ctx<'js>, class: Class, lanes: &[(&str, f32)]) -> rquickjs::Result<Value<'js>> {
  let object = class.bare(ctx)?;
  for (name, lane) in lanes {
    object.set(*name, f64::from(*lane))?;
  }
  Ok(object.into_value())
}
