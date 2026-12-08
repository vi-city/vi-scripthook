use std::fmt::Write;

use vi_js::declare;
use vi_natives::{NATIVES, NativeInfo};

const GLOBALS: &str = "
/**
 * Resolves in the first frame at least `ms` later, and never in the same frame. `await wait(0)` yields until the
 * next frame.
 */
declare function wait(ms: number): Promise<void>;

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
