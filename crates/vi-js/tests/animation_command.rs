use std::{
  sync::atomic::{AtomicUsize, Ordering},
  time::{Duration, Instant},
};

use vi_js::{Engine, declare};
use vi_natives::{
  Vector3,
  animation_command::{
    AnimationCommand, AnimationCommandSource, CREATE_DIRECTION, CREATE_EXTENDED, CREATE_SOURCE, CommandRoot,
    DirectionCommand, Error, ExtendedControls, SourceRoot, SourceSetting, set_source_maker,
  },
};

static SOURCES: AtomicUsize = AtomicUsize::new(0);
static COMMANDS: AtomicUsize = AtomicUsize::new(0);

struct Source;

impl SourceRoot for Source {
  fn is_valid(&self) -> bool {
    SOURCES.load(Ordering::Relaxed) == 1
  }

  fn command(&self, args: DirectionCommand, extended: Option<ExtendedControls>) -> Result<AnimationCommand, Error> {
    assert_eq!(args.mode, 0xA1D9_2518);
    assert_eq!(args.keys, [3, 40]);
    assert_eq!(args.blend.to_bits(), 0.5_f32.to_bits());
    assert_eq!(args.options, [5, 6, 7]);
    assert_eq!(
      args.directions,
      [Vector3::new(1.0, 2.0, 3.0), Vector3::new(4.0, 5.0, 6.0)]
    );
    assert!(args.enabled);
    if let Some(extended) = extended {
      assert_eq!(
        extended.values.map(f32::to_bits),
        [-0.25_f32, 0.5_f32].map(f32::to_bits)
      );
      assert_eq!(extended.flags, 21);
      assert_eq!(extended.option, 9);
      assert_eq!(extended.pairs, [0x4000_0000_3F80_0000, 1, 2]);
    }
    COMMANDS.fetch_add(1, Ordering::Relaxed);
    Ok(AnimationCommand::new(Command))
  }
}

impl Drop for Source {
  fn drop(&mut self) {
    SOURCES.fetch_sub(1, Ordering::Relaxed);
  }
}

struct Command;

impl CommandRoot for Command {
  fn is_valid(&self) -> bool {
    COMMANDS.load(Ordering::Relaxed) != 0
  }
}

impl Drop for Command {
  fn drop(&mut self) {
    COMMANDS.fetch_sub(1, Ordering::Relaxed);
  }
}

#[test]
fn both_animation_commands_require_a_branded_source_and_keep_their_roots() {
  set_source_maker(|settings| {
    assert_eq!(
      settings,
      [
        SourceSetting::AngleFromDirection([1.0, 2.0]),
        SourceSetting::Scalar { slot: 12, value: 0.25 },
        SourceSetting::Direction(Vector3::new(1.0, 0.0, 0.0)),
      ]
    );
    SOURCES.fetch_add(1, Ordering::Relaxed);
    Ok(AnimationCommandSource::new(Source))
  })
  .expect("set source factory");
  let declarations = [CREATE_SOURCE, CREATE_DIRECTION, CREATE_EXTENDED].map(|hash| {
    let native = vi_natives::NATIVES
      .iter()
      .find(|native| native.hash == hash)
      .expect("constructor");
    declare::signature(native).expect("typed constructor")
  });
  assert!(declarations[0].ends_with(": AnimationCommandSource"));
  assert!(
    declarations[1..]
      .iter()
      .all(|decl| decl.contains("source: AnimationCommandSource") && decl.ends_with(": AnimationCommand"))
  );

  let engine = Engine::new(Duration::from_millis(200)).expect("test engine");
  let script = r"
    const source = natives.createAnimationCommandSource([
      { slot: 9, value: { x: 1, y: 2 } },
      { slot: 12, value: 0.25 },
      { slot: 32, value: new Vector3(1, 0, 0) },
    ]);
    const normal = natives.createAnimationDirectionCommand;
    const extended = natives.createExtendedAnimationCommand;
    const args = [0xA1D92518, source, 3, 40, 0.5, 5, 6, 7, new Vector3(1, 2, 3), {x:4, y:5, z:6}];
    const command = normal(...args, true);
    const ex = extended(...args, -0.25, 0.5, 21, 9, 0x400000003F800000n, 1n, 2, true);
    if (!source.isValid() || !command.isValid() || !ex.isValid()) return false;
    const reject = (call) => {
      try { call(); return false; } catch (_) { return true; }
    };
    return reject(() => normal(0, command, ...args.slice(2), true))
      && reject(() => normal(0, Object.create(Object.getPrototypeOf(source)), ...args.slice(2), true))
      && reject(() => normal(...args, 1))
      && reject(() => normal(...args.slice(0,9), {x:3e38, y:3e38, z:0}, true))
      && reject(() => extended(...args, 0, 0, 32, 0, 0, 0, 0, false))
      && reject(() => natives.createAnimationCommandSource([{slot:23, value:0.5}]))
      && reject(() => command.isValid.call(source));
  ";
  let id = engine.eval(script, None, Instant::now()).expect("run script");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
  drop(engine);
  assert_eq!(SOURCES.load(Ordering::Relaxed), 0);
  assert_eq!(COMMANDS.load(Ordering::Relaxed), 0);
}
