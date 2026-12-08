//! `keys` and `mouse`: the keyboard and the mouse, as the host tells of them once for every tick. A script names a
//! key as it is written on it (`F6`, `A`, `Space`), and a mouse button `Mouse1` to `Mouse5`.
//!
//! What a script asks is answered from the frame the host last gave, so every script sees the same in a tick: a
//! key that went down and came up between two ticks was pressed in the second, and is not held in it.

use std::{fmt, sync::OnceLock};

use parking_lot::RwLock;
use rquickjs::{Ctx, Exception, Function, Object};

/// The key or the mouse button named so, as a number below 256 that the host knows it by; `None` for a name that is
/// neither.
pub type KeyNamer = fn(name: &str) -> Option<u16>;

/// Some of the keys and the mouse buttons, by their numbers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeySet([u64; 4]);

impl KeySet {
  pub const fn new() -> Self {
    Self([0; 4])
  }

  /// A number of 256 or more is no key, and is left out.
  pub fn insert(&mut self, key: u16) {
    if let Some(part) = self.0.get_mut(usize::from(key / 64)) {
      *part |= 1 << (key % 64);
    }
  }

  pub fn remove(&mut self, key: u16) {
    if let Some(part) = self.0.get_mut(usize::from(key / 64)) {
      *part &= !(1 << (key % 64));
    }
  }

  pub fn contains(&self, key: u16) -> bool {
    self
      .0
      .get(usize::from(key / 64))
      .is_some_and(|part| part & (1 << (key % 64)) != 0)
  }
}

/// What the keyboard and the mouse did, for one tick.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Frame {
  /// The keys and buttons held as the tick begins.
  pub held: KeySet,
  /// Those that went down since the tick before, and those that came up: one that did both is in both.
  pub pressed: KeySet,
  pub released: KeySet,
  /// The characters typed since the tick before.
  pub typed: String,
  /// The notches the wheel turned since the tick before: away from the person above zero.
  pub wheel: f32,
  /// How far the mouse moved since the tick before, in its own counts: right and down above zero.
  pub moved: (i32, i32),
  /// Where the pointer is in the game's window, in pixels from its top left; `None` when that is not known.
  pub pointer: Option<(i32, i32)>,
}

impl Frame {
  pub const fn new() -> Self {
    Self {
      held: KeySet::new(),
      pressed: KeySet::new(),
      released: KeySet::new(),
      typed: String::new(),
      wheel: 0.0,
      moved: (0, 0),
      pointer: None,
    }
  }
}

static NAMER: OnceLock<KeyNamer> = OnceLock::new();
static FRAME: RwLock<Frame> = RwLock::new(Frame::new());

#[derive(Debug, PartialEq, Eq)]
pub struct NamerAlreadySet;

impl fmt::Display for NamerAlreadySet {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("the keys have their names already")
  }
}

impl std::error::Error for NamerAlreadySet {}

/// Gives the scripts the keyboard and the mouse. The host does this once; without it `keys` and `mouse` throw.
pub fn set_namer(namer: KeyNamer) -> Result<(), NamerAlreadySet> {
  NAMER.set(namer).map_err(|_| NamerAlreadySet)
}

/// What the scripts are told from now on. The host gives a frame before each tick.
pub fn set_frame(frame: Frame) {
  *FRAME.write() = frame;
}

/// The number of the key a script named, or what to throw.
fn key(ctx: &Ctx<'_>, name: &str) -> rquickjs::Result<u16> {
  let namer = NAMER
    .get()
    .ok_or_else(|| Exception::throw_message(ctx, "keys: there is no keyboard here"))?;
  namer(name).ok_or_else(|| {
    let named = "a key is named as on it: F1 to F24, A to Z, 0 to 9, Space, Enter…; a mouse button Mouse1 to Mouse5";
    Exception::throw_message(ctx, &format!("keys: \"{name}\" is no key; {named}"))
  })
}

/// What `mouse` reads needs a host too: the same one that names the keys.
fn told(ctx: &Ctx<'_>) -> rquickjs::Result<()> {
  match NAMER.get() {
    Some(_) => Ok(()),
    None => Err(Exception::throw_message(ctx, "mouse: there is no mouse here")),
  }
}

pub fn install<'js>(ctx: &Ctx<'js>) -> rquickjs::Result<()> {
  let keys = Object::new(ctx.clone())?;
  let asks = |of: fn(&Frame) -> &KeySet| {
    Function::new(ctx.clone(), move |ctx: Ctx<'_>, name: String| {
      let key = key(&ctx, &name)?;
      Ok::<bool, rquickjs::Error>(of(&FRAME.read()).contains(key))
    })
  };
  keys.set("isDown", asks(|frame| &frame.held)?)?;
  keys.set("pressed", asks(|frame| &frame.pressed)?)?;
  keys.set("released", asks(|frame| &frame.released)?)?;
  keys.set(
    "typed",
    Function::new(ctx.clone(), |ctx: Ctx<'_>| {
      told(&ctx)?;
      Ok::<String, rquickjs::Error>(FRAME.read().typed.clone())
    })?,
  )?;
  ctx.globals().set("keys", keys)?;

  let mouse = Object::new(ctx.clone())?;
  mouse.set(
    "wheel",
    Function::new(ctx.clone(), |ctx: Ctx<'_>| {
      told(&ctx)?;
      Ok::<f64, rquickjs::Error>(f64::from(FRAME.read().wheel))
    })?,
  )?;
  mouse.set(
    "moved",
    Function::new(ctx.clone(), |ctx: Ctx<'js>| {
      told(&ctx)?;
      let moved = FRAME.read().moved;
      point(&ctx, moved)
    })?,
  )?;
  mouse.set(
    "position",
    Function::new(ctx.clone(), |ctx: Ctx<'js>| {
      told(&ctx)?;
      let pointer = FRAME.read().pointer;
      pointer.map(|at| point(&ctx, at)).transpose()
    })?,
  )?;
  ctx.globals().set("mouse", mouse)
}

fn point<'js>(ctx: &Ctx<'js>, (x, y): (i32, i32)) -> rquickjs::Result<Object<'js>> {
  let point = Object::new(ctx.clone())?;
  point.set("x", x)?;
  point.set("y", y)?;
  Ok(point)
}
