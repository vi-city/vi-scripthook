//! Calls of one script's functions from another. Each script has an engine of its own, and a value of one engine
//! cannot be used in another: what crosses is a copy, made here.

use std::{
  cell::RefCell,
  sync::{Arc, Weak},
  time::Instant,
};

use parking_lot::Mutex;
use rquickjs::{Array, BigInt, Ctx, Exception, Function, Object, Type, Value, function::Rest, object::Property};

use crate::{math::Class, scripts::Registry};

/// Deeper than this, a value is taken to refer to itself.
const DEEPEST: usize = 64;

/// A value of a script, copied out of its engine.
#[derive(Debug, Clone, PartialEq)]
pub enum Copied {
  Undefined,
  Null,
  Bool(bool),
  Number(f64),
  BigInt(i64),
  String(String),
  Array(Vec<Copied>),
  /// An object's own enumerable properties, in order.
  Object(Vec<(String, Copied)>),
  /// A vector or a quaternion (`math`): its properties, and the class it is of again in the other script.
  Made(Class, Vec<(String, Copied)>),
}

impl Copied {
  pub fn of(value: &Value<'_>) -> Result<Self, String> {
    copy(value, 0)
  }

  pub fn into_value<'js>(self, ctx: &Ctx<'js>) -> rquickjs::Result<Value<'js>> {
    Ok(match self {
      Copied::Undefined => Value::new_undefined(ctx.clone()),
      Copied::Null => Value::new_null(ctx.clone()),
      Copied::Bool(bool) => Value::new_bool(ctx.clone(), bool),
      Copied::Number(number) => Value::new_number(ctx.clone(), number),
      Copied::BigInt(number) => BigInt::from_i64(ctx.clone(), number)?.into_value(),
      Copied::String(text) => rquickjs::String::from_str(ctx.clone(), &text)?.into_value(),
      Copied::Array(items) => {
        let array = Array::new(ctx.clone())?;
        for (index, item) in items.into_iter().enumerate() {
          array.set(index, item.into_value(ctx)?)?;
        }
        array.into_value()
      }
      Copied::Object(fields) => filled(ctx, Object::new(ctx.clone())?, fields)?,
      Copied::Made(class, fields) => filled(ctx, class.bare(ctx)?, fields)?,
    })
  }
}

fn filled<'js>(ctx: &Ctx<'js>, object: Object<'js>, fields: Vec<(String, Copied)>) -> rquickjs::Result<Value<'js>> {
  for (key, field) in fields {
    object.set(key, field.into_value(ctx)?)?;
  }
  Ok(object.into_value())
}

fn copy(value: &Value<'_>, depth: usize) -> Result<Copied, String> {
  if depth > DEEPEST {
    return Err(format!(
      "a value nested more than {DEEPEST} deep, or one that holds itself"
    ));
  }
  let unlike = |what: &str| Err(format!("{what} cannot be passed to another script: only data can"));
  Ok(match value.type_of() {
    Type::Undefined | Type::Uninitialized => Copied::Undefined,
    Type::Null => Copied::Null,
    Type::Bool => Copied::Bool(value.as_bool().unwrap_or_default()),
    Type::Int | Type::Float => Copied::Number(value.as_number().unwrap_or_default()),
    Type::BigInt => {
      let big = value.as_big_int().cloned().ok_or("a bigint that is not one")?;
      Copied::BigInt(big.to_i64().map_err(|_| "a bigint wider than 64 bits".to_owned())?)
    }
    Type::String => Copied::String(
      value
        .as_string()
        .and_then(|text| text.to_string().ok())
        .ok_or("a string that is not text")?,
    ),
    Type::Array => {
      let array = value.as_array().ok_or("an array that is not one")?;
      let items = array
        .iter::<Value<'_>>()
        .map(|item| copy(&item.map_err(|error| error.to_string())?, depth + 1));
      Copied::Array(items.collect::<Result<_, _>>()?)
    }
    Type::Object | Type::Exception => {
      let object = value.as_object().ok_or("an object that is not one")?;
      let fields = object.props::<String, Value<'_>>().map(|field| {
        let (key, value) = field.map_err(|error| error.to_string())?;
        Ok((key, copy(&value, depth + 1)?))
      });
      let fields = fields.collect::<Result<_, String>>()?;
      match Class::of(object) {
        Some(class) => Copied::Made(class, fields),
        None => Copied::Object(fields),
      }
    }
    Type::Function | Type::Constructor => return unlike("a function"),
    Type::Promise => return unlike("a promise (async functions are not yet callable from another script)"),
    Type::Symbol => return unlike("a symbol"),
    Type::Proxy => return unlike("a proxy"),
    Type::Module | Type::Unknown => return unlike("this value"),
  })
}

thread_local! {
  /// The scripts this thread is inside, innermost last: a script that waits on a call cannot be called back.
  static INSIDE: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// The scripts whose calls led into the one this thread is in, outermost first: `hud`, or `hud -> racing`. `None`
/// in a script's own turn.
pub fn callers() -> Option<String> {
  INSIDE.with_borrow(|inside| match inside.split_last() {
    Some((_, callers)) if !callers.is_empty() => Some(callers.join(" -> ")),
    _ => None,
  })
}

/// Marks this thread as inside the script `name` until the guard goes.
pub struct Inside;

impl Inside {
  pub fn enter(name: &str) -> Result<Self, String> {
    INSIDE.with_borrow_mut(|inside| {
      if inside.iter().any(|entered| entered == name) {
        let chain = [inside.as_slice(), &[name.to_owned()]].concat().join(" -> ");
        return Err(format!(
          "{name} cannot be called back while it waits on a call ({chain})"
        ));
      }
      inside.push(name.to_owned());
      Ok(Inside)
    })
  }
}

impl Drop for Inside {
  fn drop(&mut self) {
    INSIDE.with_borrow_mut(|inside| inside.pop());
  }
}

/// `__viCall(script, export, ...args)`, which the modules `script:<name>` call their functions by. A call takes
/// the time of the caller, whose `deadline` it is.
pub fn install<'js>(
  ctx: &Ctx<'js>,
  registry: Weak<Registry>,
  deadline: Arc<Mutex<Option<Instant>>>,
) -> rquickjs::Result<()> {
  let call = Function::new(
    ctx.clone(),
    move |ctx: Ctx<'js>, script: String, export: String, args: Rest<Value<'js>>| {
      let fail = |message: String| Exception::throw_message(&ctx, &message);
      let registry = registry
        .upgrade()
        .ok_or_else(|| fail("the scripts are being stopped".to_owned()))?;
      let args = args
        .0
        .iter()
        .map(Copied::of)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|why| fail(format!("{script}.{export}: an argument: {why}")))?;
      let deadline = *deadline.lock();
      let result = Registry::call(&registry, &script, &export, args, deadline).map_err(fail)?;
      result.into_value(&ctx)
    },
  )?;
  ctx.globals().prop("__viCall", Property::from(call))
}
