//! `unsafe`: the invoker runs the game's handlers through pointers.

#![allow(unsafe_code)]

use std::{collections::HashMap, fmt, mem, sync::OnceLock};

use vi_core::{
  call::{self, Handler},
  pe::ImageView,
  vm,
};
use vi_natives::{
  NativeInfo, Source,
  signature::{Param, Value},
};

use crate::{sources, tasks};

/// The prototypes' name for what an async command returns.
const TASK: &str = "managedTask";

struct Handled {
  address: usize,
  /// Where what the command returns is a managed task.
  task: Option<Async>,
}

#[derive(Clone, Copy)]
struct Async {
  command: &'static str,
  /// Which of the cells the command takes is its cancellation token.
  token: Option<usize>,
}

impl Async {
  fn of(native: &NativeInfo) -> Option<Self> {
    matches!(native.ret, Some(Value::Opaque { name: TASK, .. })).then(|| {
      let mut cell = 0;
      let mut token = None;
      for parameter in native.params {
        let cells = match parameter.param {
          Param::Value(value) => value.cells(),
          _ => 1,
        };
        if parameter.param == Param::Value(Value::CancellationToken) {
          token = Some(cell);
        }
        cell += cells;
      }
      Self {
        command: native.name,
        token,
      }
    })
  }
}

static HANDLERS: OnceLock<HashMap<u64, Handled>> = OnceLock::new();

pub fn register_entity_resolver(base: usize, image: &ImageView<'_>) {
  let rva = match vm::entity_resolver(image) {
    Ok(rva) => rva,
    Err(error) => {
      tracing::warn!(%error, "natives that resolve Entity references are unavailable on this image");
      return;
    }
  };
  // SAFETY: the build and resolver code at this RVA have been checked. The loader keeps the game image mapped,
  // and the resolver is used only on the script thread with a two-cell Entity handle.
  let result = unsafe {
    vi_natives::set_entity_resolver(mem::transmute::<usize, vi_natives::EntityResolver>(base + rva as usize))
  };
  if let Err(error) = result {
    tracing::warn!(%error, "entity resolver registration rejected");
  }
}

#[derive(Debug, PartialEq, Eq)]
pub enum RegisterError {
  /// The game has no handler for some commands `vi-natives` wraps: how many, and one of them.
  Missing {
    count: usize,
    example: &'static str,
  },
  AlreadyRegistered,
}

impl fmt::Display for RegisterError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      RegisterError::Missing { count, example } => {
        write!(
          f,
          "the game has no handler for {count} wrapped command(s), {example} among them"
        )
      }
      RegisterError::AlreadyRegistered => f.write_str("the native handlers are registered already"),
    }
  }
}

impl std::error::Error for RegisterError {}

/// Connects the wrappers of `vi-natives` to the game's handlers, given by address for each hash.
///
/// # Safety
///
/// Each address must be that of the game's handler for its hash, or of a trampoline that runs it.
pub unsafe fn register(handlers: HashMap<u64, usize>) -> Result<(), RegisterError> {
  let mut missing = vi_natives::NATIVES
    .iter()
    .filter(|native| !handlers.contains_key(&native.hash));
  if let Some(example) = missing.next() {
    return Err(RegisterError::Missing {
      count: 1 + missing.count(),
      example: example.name,
    });
  }
  let tasks: HashMap<u64, Async> = vi_natives::NATIVES
    .iter()
    .filter_map(|native| Some((native.hash, Async::of(native)?)))
    .collect();
  let handled = handlers
    .into_iter()
    .map(|(hash, address)| {
      let task = tasks.get(&hash).copied();
      (hash, Handled { address, task })
    })
    .collect();
  HANDLERS.set(handled).map_err(|_| RegisterError::AlreadyRegistered)?;
  vi_natives::set_invoker(invoke).map_err(|_| RegisterError::AlreadyRegistered)
}

unsafe fn invoke(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  let handler = HANDLERS
    .get()
    .and_then(|handlers| handlers.get(&hash))
    .expect("`register` found a handler for every wrapped command before it set this invoker");
  let token = handler.task.and_then(|task| task.token);
  let source = token.and_then(|token| match *args.get(token)? {
    // An async command given no token is given the scripthook's own, so that its task can be cancelled.
    0 => {
      let source = sources::make()?;
      args[token] = source.token();
      Some(source)
    }
    given => sources::of(given),
  });
  // SAFETY: `register`'s caller vouched that this is the handler of the command, and the wrapper's caller for the
  // rest.
  unsafe { call::call(mem::transmute::<usize, Handler>(handler.address), args, ret) }
  if hash == vi_natives::scoped_event::PREPARE_EVENT_LIST {
    crate::scoped_event::note_prepared_list(args, ret);
  }
  if let (Some(task), Some(&made)) = (handler.task, ret.first())
    && made != 0
  {
    tasks::made(task.command, made as usize, source);
  }
}
