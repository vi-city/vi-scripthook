use std::fmt::Write;

use vi_js::declare;
use vi_natives::{NATIVES, NativeInfo};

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

fn member(text: &mut String, native: &NativeInfo) {
  let name = declare::name(native);
  let hash = native.hash;
  let namespace = native.namespace;
  let what = if native.name == name {
    format!(
      "Known only by its hash, in {namespace}: nobody has worked out what it does, and its parameters are a guess."
    )
  } else {
    format!("`{}` in {namespace}, `0x{hash:016X}`.", native.name)
  };
  // Writing to a `String` cannot fail.
  let _ = match declare::signature(native) {
    Some(signature) => writeln!(
      text,
      "  /**\n   * {what}\n   *\n   * Catalog confidence: {}.\n   */\n  {name}{signature};",
      native.confidence
    ),
    None => writeln!(
      text,
      "  /**\n   * {what}\n   *\n   * @deprecated It takes a raw pointer, which a script cannot pass.\n   */\n  \
       {name}(...cannot: never[]): never;"
    ),
  };
}
