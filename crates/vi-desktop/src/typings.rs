use std::fmt::Write;

use vi_js::declare;
use vi_natives::{
  NATIVES, NativeInfo,
  signature::{Access, Param, Pointee, Value},
};

const GLOBALS: &str = "
/**
 * Resolves in the first frame at least `ms` later, and never in the same frame. `await wait(0)` yields until the
 * next frame.
 */
declare function wait(ms: number): Promise<void>;

/** Calls `callback` once, in the first frame at least `ms` later. Returns the number that stops it. */
declare function setTimeout<A extends unknown[]>(callback: (...args: A) => void, ms?: number, ...args: A): number;

/**
 * Calls `callback` every `ms`, counted from the frame of the last call: at most once a frame, and a frame that
 * comes late is not made up for. Returns the number that stops it.
 */
declare function setInterval<A extends unknown[]>(callback: (...args: A) => void, ms?: number, ...args: A): number;

/**
 * Calls `callback` once a frame, from the next one on. When it returns a promise, the next call waits for it. An
 * error it throws ends it. Returns the number that stops it.
 */
declare function setTick(callback: () => void | Promise<void>): number;

/** Stops what `setTimeout`, `setInterval` or `setTick` started. */
declare function clearTimeout(id: number | undefined): void;
/** Stops what `setTimeout`, `setInterval` or `setTick` started. */
declare function clearInterval(id: number | undefined): void;
/** Stops what `setTimeout`, `setInterval` or `setTick` started. */
declare function clearTick(id: number | undefined): void;

/**
 * The keyboard and the mouse's buttons, while the game's window is in front. What is asked is answered for the
 * frame: every script sees the same in it.
 *
 * A key is named as on it: `F6`, `A`, `7`, `Space`, `Enter`, `Shift`, `Ctrl`, `Alt` (and `LShift`, `RCtrl`…), `Up`,
 * `Down`, `Left`, `Right`, `Escape`, `Tab`, `Backspace`, `Insert`, `Delete`, `Home`, `End`, `PageUp`, `PageDown`,
 * `CapsLock`, `Num0` to `Num9`, `NumAdd`, `Minus`, `Comma`…; a mouse button `Mouse1` (left), `Mouse2` (right),
 * `Mouse3` (the wheel), `Mouse4` and `Mouse5`. A name that is neither throws.
 */
declare const keys: {
  /** Whether the key or button is held as the frame begins. False while another program is in front. */
  isDown(name: string): boolean;
  /** Whether it went down since the frame before: once for a press, however long it is held, however short. */
  pressed(name: string): boolean;
  /** Whether it came up since the frame before. */
  released(name: string): boolean;
  /** The characters typed since the frame before, as the keyboard's layout has them. Enter and the like are keys. */
  typed(): string;
};

/** The mouse, while the game's window is in front. Its buttons are with `keys`. */
declare const mouse: {
  /** The notches the wheel turned since the frame before: away from the person above zero. */
  wheel(): number;
  /** How far the mouse moved since the frame before, in its own counts: right and down above zero. */
  moved(): { x: number; y: number };
  /**
   * Where the pointer is in the game's window, in pixels from its top left; `null` when another program is in
   * front. The game keeps the pointer in the middle while it is played: `moved` is what a camera follows.
   */
  position(): { x: number; y: number } | null;
};

/** Written to `vi_scripthook.log`, and shown in the console. */
declare const console: {
  log(...values: unknown[]): void;
  info(...values: unknown[]): void;
  warn(...values: unknown[]): void;
  error(...values: unknown[]): void;
};
";

/// What a script sees, as a TypeScript declaration file: the editor completes and checks code against it.
pub fn declarations() -> String {
  let mut text = String::from(declare::TYPES);
  text.push_str("\n/** The game's commands. */\ndeclare const natives: {\n");
  for native in NATIVES {
    member(&mut text, native);
  }
  text.push_str("};\n");
  text.push_str(GLOBALS);
  text
}

/// A command as a member of `natives`, its documentation laid out as the editor's tooltip shows it: the catalog's
/// name and the hash, then each parameter, what comes back, and how sure the catalog is.
fn member(text: &mut String, native: &NativeInfo) {
  let name = declare::name(native);
  let hash = native.hash;
  let namespace = native.namespace;
  let what = if native.name == name {
    format!(
      "`{name}` in {namespace}\n   *\n   * Known only by its hash: nobody has worked out what it does, and its parameters \
       are a guess."
    )
  } else {
    format!("`{}` `0x{hash:016X}` in {namespace}", native.name)
  };
  let mut tags = String::new();
  // Writing to a `String` cannot fail.
  for (param, note) in parameter_notes(native) {
    let _ = writeln!(tags, "   * @param {param} {note}");
  }
  if let Some(note) = return_note(native) {
    let _ = writeln!(tags, "   * @returns {note}");
  }
  let confidence = native.confidence;
  let _ = writeln!(
    tags,
    "   * @confidence {confidence} \u{2014} how sure the catalog is of this signature"
  );
  let _ = match declare::signature(native) {
    Some(signature) => writeln!(text, "  /**\n   * {what}\n   *\n{tags}   */\n  {name}{signature};"),
    None => writeln!(
      text,
      "  /**\n   * {what}\n   *\n   * @deprecated It takes a raw pointer, which a script cannot pass.\n   */\n  \
       {name}(...cannot: never[]): never;"
    ),
  };
}

/// What each parameter a script passes is, in a few words, in the order it passes them.
fn parameter_notes(native: &NativeInfo) -> Vec<(&'static str, String)> {
  native
    .params
    .iter()
    .filter_map(|(name, param)| match *param {
      Param::Value(kind) => Some((*name, value_note(kind).to_owned())),
      Param::Text => Some((*name, "text".to_owned())),
      Param::Reference {
        access: Access::Out, ..
      }
      | Param::Pointer => None,
      Param::Reference { pointee, .. } => Some((*name, format!("{}, read and written back", pointee_note(pointee)))),
    })
    .collect()
}

fn return_note(native: &NativeInfo) -> Option<String> {
  let written = native
    .params
    .iter()
    .any(|(_, param)| matches!(param, Param::Reference { .. }));
  match (native.ret, written) {
    (Some(kind), false) => Some(value_note(kind).to_owned()),
    (Some(kind), true) => Some(format!(
      "{}, then what each pointer holds after the call",
      value_note(kind)
    )),
    (None, true) => Some("what each pointer holds after the call".to_owned()),
    (None, false) => None,
  }
}

fn value_note(kind: Value) -> &'static str {
  match kind {
    Value::Int { wide: false } => "a whole number",
    Value::Int { wide: true } => "a 64-bit whole number, a bigint",
    Value::Float => "a number",
    Value::Bool => "true or false",
    Value::Hash { wide: false } => "a hash",
    Value::Hash { wide: true } => "a 64-bit hash, a bigint",
    Value::Raw => "a value the catalog does not know, a bigint",
    Value::Vector3 => "a position { x, y, z }",
    Value::Entity => "an entity handle",
    Value::Handle => "a handle",
  }
}

fn pointee_note(pointee: Pointee) -> &'static str {
  match pointee {
    Pointee::Vector3 => "a position { x, y, z }",
    Pointee::Float => "a number",
    Pointee::Int => "a whole number",
    Pointee::Bool32 | Pointee::Bool8 => "true or false",
    Pointee::Hash32 | Pointee::Hash64 => "a hash",
  }
}
