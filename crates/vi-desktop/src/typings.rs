use std::fmt::Write;

use vi_js::declare;
use vi_natives::{
  NATIVES, NativeInfo, Parameter,
  signature::{Access, Param, TaskResult, Value},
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

/** What a signal's listeners are called with. */
interface AbortEvent {
  readonly type: \"abort\";
  readonly target: AbortSignal;
  readonly currentTarget: AbortSignal;
}

/**
 * Says to whoever it was handed to that the work should stop, as on the web. An `AbortController` has one; the
 * others are made by `AbortSignal.abort`, `AbortSignal.timeout` and `AbortSignal.any`.
 */
declare class AbortSignal {
  private constructor();
  readonly aborted: boolean;
  /**
   * What it was aborted with: what `abort` was given, or else a `DOMException` named `AbortError`, `TimeoutError`
   * after a timeout. `undefined` until then.
   */
  readonly reason: any;
  /** Called when it aborts, among the listeners. */
  onabort: ((this: AbortSignal, event: AbortEvent) => void) | null;
  /** Throws `reason` once it is aborted. */
  throwIfAborted(): void;
  /** Calls `listener` when it aborts, once, in the order the listeners were added. `abort` is its only event. */
  addEventListener(type: \"abort\", listener: (this: AbortSignal, event: AbortEvent) => void): void;
  removeEventListener(type: \"abort\", listener: (this: AbortSignal, event: AbortEvent) => void): void;
  /** A signal that is aborted already. */
  static abort(reason?: unknown): AbortSignal;
  /** A signal that aborts in the first frame at least `ms` later. It is a timeout of the script until then. */
  static timeout(ms: number): AbortSignal;
  /** A signal that aborts when the first of `signals` does, with its reason. */
  static any(signals: Iterable<AbortSignal>): AbortSignal;
}

/** Aborts its `signal`, which is handed to what should be stoppable. */
declare class AbortController {
  readonly signal: AbortSignal;
  /** Aborts the signal and calls its listeners, the first time. `reason` is what the signal then holds. */
  abort(reason?: unknown): void;
}

/**
 * Text the script keeps under keys of its own, from one run of the game to the next. Each script has its own, and
 * the snippets share one. A script may keep 1 MB, its keys and its values together. What is set is read back at
 * once, and written to the disk within a second or so, and when the script is stopped.
 */
declare const localStorage: {
  /** How many keys there are. */
  readonly length: number;
  /** The key at this place among the keys in the order of their text, or `null`. */
  key(index: number): string | null;
  /** What is kept under the key, or `null`. */
  getItem(key: string): string | null;
  /**
   * Keeps the value under the key, as text. Past the script's 1 MB it throws a `DOMException` named
   * `QuotaExceededError`, and what was kept stays.
   */
  setItem(key: string, value: string | number | boolean | bigint): void;
  removeItem(key: string): void;
  /** Removes every key of the script. */
  clear(): void;
};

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

/**
 * Documents shown in the game's picture: menus and the like, written in RML and RCSS (RmlUi's HTML and CSS) and
 * drawn over every frame of the game. A document is known by the number `load` gives.
 *
 * What is asked is done before the next frame is drawn, and not waited for: what fails then (a file that is no
 * document, an id no element has) is said in the log, not thrown. A script's documents are closed with the script,
 * and a snippet's when its run is stopped.
 * `[ui] enabled = false` in `vi_scripthook_conf.toml` turns it off; off, these throw.
 */
declare const ui: {
  /**
   * Loads the document of an `.rml` file and shows it. The file is named by a path from the script's own folder
   * (`menu.rml`, `pages/map.rml`), and by a snippet from the snippets folder. Nothing outside that folder is
   * read: a full path, or one that leads out of it, throws, and a document reads the style sheets and images it
   * names only under the folders of the scripts. A script that is one file has no files. Text is in the font
   * family `Segoe UI`, or in one `loadFont` brought.
   */
  load(file: string): number;
  /**
   * Brings the font of a `.ttf` or `.otf` file, named as `load` names a file. Documents loaded afterwards name it
   * in `font-family` by the family the file says it is, and pick among a family's files by `font-weight` and
   * `font-style`. It stays for as long as the game runs.
   */
  loadFont(file: string): void;
  /** Closes a document this script loaded. */
  close(document: number): void;
  /** Shows a document, or hides it with all it holds. */
  show(document: number, visible: boolean): void;
  /** Replaces what is inside the element of this id with `rml`. */
  setContent(document: number, id: string, rml: string): void;
  /** Gives the element of this id a class, or takes it away. */
  setClass(document: number, id: string, name: string, on: boolean): void;
  /**
   * Sets one property of the element's own style, written as a style sheet writes it: `left` and `120px`. For what
   * changes every frame, such as where an element is; what a class can say belongs in the style sheet.
   */
  setStyle(document: number, id: string, property: string, value: string): void;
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
  let mut text = declare::types(NATIVES);
  text.push_str("\n/** The game's commands. */\ndeclare const natives: {\n");
  for native in NATIVES {
    member(&mut text, native);
    raw_member(&mut text, native);
    for other in declare::aliases(native) {
      alias(&mut text, native, &other);
    }
  }
  text.push_str("};\n");
  text.push_str(GLOBALS);
  text
}

/// A command as a member of `natives`, its documentation laid out as the editor's tooltip shows it: the command's
/// name and hash, what it does, then each parameter, what comes back, and how sure the name is.
fn member(text: &mut String, native: &NativeInfo) {
  let name = declare::name(native);
  let hash = native.hash;
  let mut what = if native.name == name {
    format!("`{name}`\n   *\n   * Known only by its hash: nobody has named it.")
  } else {
    format!("`{}` `0x{hash:016X}`", native.name)
  };
  if !native.comment.is_empty() {
    // The comment is the prototypes' own text, and must not end the documentation it is put into.
    what.push_str(&format!("\n   *\n   * {}", native.comment.replace("*/", "* /")));
  }
  let mut tags = String::new();
  // Writing to a `String` cannot fail.
  let mut notes = parameter_notes(declare::own_parameters(native));
  if native.task.is_some() {
    let signal = "an `AbortSignal` that cancels the task when it aborts, if the script wants one";
    notes.push((declare::SIGNAL.to_owned(), signal.to_owned()));
  }
  for (param, note) in notes {
    let _ = writeln!(tags, "   * @param {param} {note}");
  }
  if let Some(note) = return_note(native) {
    let _ = writeln!(tags, "   * @returns {note}");
  }
  if let Some(confidence) = native.confidence {
    let _ = writeln!(
      tags,
      "   * @confidence {confidence} of 100 \u{2014} how sure the name is of what the command does"
    );
  }
  let _ = match declare::signature(native) {
    Some(signature) => writeln!(text, "  /**\n   * {what}\n   *\n{tags}   */\n  {name}{signature};"),
    None => writeln!(
      text,
      "  /**\n   * {what}\n   *\n   * @deprecated It takes a raw pointer, which a script cannot pass.\n   */\n  \
       {name}(...cannot: never[]): never;"
    ),
  };
}

/// Another name of a command: the same member again, which the editor strikes through and points at the name to
/// use.
fn alias(text: &mut String, native: &NativeInfo, alias: &str) {
  let name = declare::name(native);
  let signature = declare::signature(native).unwrap_or_else(|| "(...cannot: never[]): never".to_owned());
  // Writing to a `String` cannot fail.
  let _ = writeln!(
    text,
    "  /**\n   * @deprecated Another name for `{name}`, the same command: use that.\n   */\n  {alias}{signature};"
  );
  if let Some(signature) = declare::raw_signature(native) {
    let _ = writeln!(
      text,
      "  /**\n   * @deprecated Another name for `{}`, the same command: use that.\n   */\n  {}{signature};",
      declare::raw_name(&name),
      declare::raw_name(alias)
    );
  }
}

/// An async command once more, as the member that takes all the command does and gives its task.
fn raw_member(text: &mut String, native: &NativeInfo) {
  let Some(signature) = declare::raw_signature(native) else {
    return;
  };
  let name = declare::name(native);
  let mut tags = String::new();
  // Writing to a `String` cannot fail.
  for (param, note) in parameter_notes(native.params) {
    let _ = writeln!(tags, "   * @param {param} {note}");
  }
  let _ = writeln!(
    text,
    "  /**\n   * `{}` as the game's own scripts call it: with the index of the type of its task, and giving the \
     task. `{name}` works that index out and gives a promise.\n   *\n{tags}   * @returns the task: its `status`, \
     and `cells(count)` of its result\n   */\n  {}{signature};",
    native.name,
    declare::raw_name(&name)
  );
}

/// What each parameter a script passes is, in a few words, in the order it passes them.
fn parameter_notes<'a>(parameters: impl IntoIterator<Item = &'a Parameter>) -> Vec<(String, String)> {
  parameters
    .into_iter()
    .filter_map(|parameter| {
      let note = match parameter.param {
        Param::Value(kind) => value_note(kind),
        Param::Text => "text".to_owned(),
        Param::InputRecord(record) => format!("a `{record:?}` input record"),
        Param::ShapeTestEntityList => "an array of Entity handles to ignore".to_owned(),
        Param::EntityReference => "an Entity handle or null".to_owned(),
        Param::PackedHash32Array => "an array of 32-bit hashes".to_owned(),
        Param::SpecialAbilitySlot => "ability slot 0 or 1".to_owned(),
        Param::ScopedRecordSlot => "scoped record slot 0 or 1".to_owned(),
        Param::NetworkEntryIndex => "an unsigned 16-bit entry index".to_owned(),
        Param::AnimationData => {
          "animation dictionary and clip hashes, with optional timing, transforms and flags".to_owned()
        }
        Param::GpsRequest => {
          "a GPS slot and a position, blip, point list, or waypoint recording with optional assistance".to_owned()
        }
        Param::Managed {
          access: Access::InOut, ..
        } => "initial outfit counters, or null to start at zero".to_owned(),
        Param::Pointer if parameter.nullable => "a raw pointer: only `null` can be passed".to_owned(),
        Param::Reference {
          access: Access::Out, ..
        }
        | Param::Pointer
        | Param::ByteBufferOut { .. }
        | Param::Managed { .. } => return None,
        Param::Reference {
          pointee,
          access: Access::In,
          ..
        } => format!("{}, which the command reads", value_note(pointee)),
        Param::Reference { pointee, .. } => format!("{}, read and written back", value_note(pointee)),
      };
      let note = if parameter.nullable {
        format!("{note}, or `null`")
      } else {
        note
      };
      Some((declare::parameter_name(parameter.name), note))
    })
    .collect()
}

fn return_note(native: &NativeInfo) -> Option<String> {
  if let Some(of) = native.task {
    return Some(match of.result() {
      TaskResult::Nothing => "a promise that settles when the game ends the task".to_owned(),
      TaskResult::Value { value, .. } => format!("a promise of {}", value_note(value)),
      TaskResult::Boxed => "a promise of the cells of the struct the task's result refers to, or of `null`".to_owned(),
    });
  }
  let written: Vec<String> = native
    .params
    .iter()
    .filter_map(|parameter| match parameter.param {
      Param::Reference {
        pointee,
        access: Access::Out | Access::InOut,
        ..
      } => Some(value_note(pointee)),
      Param::ByteBufferOut { .. } => Some("a Uint8Array".to_owned()),
      Param::Managed {
        access: Access::InOut, ..
      } => Some("updated outfit counters and copied items".to_owned()),
      Param::Managed { .. } => Some("copied managed record or null".to_owned()),
      _ => None,
    })
    .collect();
  match (native.ret, written.as_slice()) {
    (Some(kind), []) => Some(value_note(kind)),
    (Some(kind), _) => Some(format!(
      "{}, then what each reference holds after the call",
      value_note(kind)
    )),
    (None, []) => None,
    (None, [only]) => Some(format!("{only}: what the command wrote")),
    (None, _) => Some("what each reference holds after the call".to_owned()),
  }
}

fn value_note(kind: Value) -> String {
  match kind {
    Value::Bool => "true or false".to_owned(),
    Value::Int { bits: 64, .. } => "a 64-bit whole number, a bigint".to_owned(),
    Value::Int { .. } => "a whole number".to_owned(),
    Value::Float => "a number".to_owned(),
    Value::Hash { wide: false } => "a hash".to_owned(),
    Value::Hash { wide: true } => "a 64-bit hash, a bigint".to_owned(),
    Value::Raw => "a value nobody has typed, a bigint".to_owned(),
    Value::Vector2 => "two numbers { x, y }".to_owned(),
    Value::Vector3 => "a position { x, y, z }".to_owned(),
    Value::Vector4 => "four numbers { x, y, z, w }".to_owned(),
    Value::KeyedRecordState => "three unsigned 32-bit fields { first, second, flags }".to_owned(),
    Value::ScopedPlacement => "a scoped placement { position, heading }".to_owned(),
    Value::VolumeComponent30Data => "volume component data { position, key, status }".to_owned(),
    Value::PedInteractionTask => "a ped interaction task { entity, guid, stateValue }".to_owned(),
    Value::CancellationToken => "an `AbortSignal` that cancels the command's task when it aborts, or `null`".to_owned(),
    Value::InteractionTargetState => "an interaction target { entity, relativePosition, position }".to_owned(),
    Value::KeyedRecordData => "a keyed record { position, typeHash }".to_owned(),
    Value::ScriptContextSlotFlags => "script context flags { flags, groups, extraFlags }".to_owned(),
    Value::TaggedParameterRecord => "a tagged parameter kind and packed DWORD payload".to_owned(),
    Value::ScopedRecordQueryResult => "scoped query result { initialized, value, tag }".to_owned(),
    Value::KeyCodeInfo => "a key-code record { key, codes }".to_owned(),
    Value::SharedState24 => "three signed 32-bit fields { dword0, dword4, dword8 }".to_owned(),
    Value::SpatialContextPositions => "two Vector3 values { primary, secondary }".to_owned(),
    Value::CameraStateRecord => "eight float32 fields in a tuple".to_owned(),
    Value::SkyCameraSwitchParameters => "a sky-camera switch record with positions and options".to_owned(),
    Value::EventStartData => "an event-start record with a content GUID and event identifiers".to_owned(),
    Value::WorldSample => "a world sample with a position and angle in degrees".to_owned(),
    Value::EmergentEntryData => "an indexed emergent entry with position, heading and state".to_owned(),
    Value::ItemInteractionStartParameters => "item interaction parameters with a cached interaction ID".to_owned(),
    Value::Dwords { name, count } => format!("a `{name}` tuple of {count} 32-bit fields in byte order"),
    Value::UiQueueMessage => "a UI queue message { eventHash, detail }".to_owned(),
    Value::Opaque { name, .. } => format!("a `{name}`, as a command gave it"),
  }
}
