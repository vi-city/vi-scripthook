use std::{
  sync::atomic::{AtomicUsize, Ordering},
  time::{Duration, Instant},
};

use vi_js::{Engine, declare};
use vi_natives::animation_record::{AnimationRecord, CREATE_ANIMATION_RECORD, RecordRoot, set_maker};

static LIVE: AtomicUsize = AtomicUsize::new(0);

struct Root;

impl RecordRoot for Root {
  fn is_valid(&self) -> bool {
    LIVE.load(Ordering::Relaxed) == 1
  }
}

impl Drop for Root {
  fn drop(&mut self) {
    LIVE.fetch_sub(1, Ordering::Relaxed);
  }
}

#[test]
fn animation_record_owns_the_vm_root_and_validates_arguments() {
  set_maker(|entries| {
    assert_eq!(entries.len(), 1);
    assert_eq!(
      entries[0].0,
      [0x78, 0x56, 0x23, 0x91, 0x34, 0x12, 0xCD, 0xAB, 2, 31, 0, 0]
    );
    LIVE.fetch_add(1, Ordering::Relaxed);
    Ok(AnimationRecord::new(Root))
  })
  .expect("install test host");
  let native = vi_natives::NATIVES
    .iter()
    .find(|native| native.hash == CREATE_ANIMATION_RECORD)
    .expect("record");
  assert_eq!(
    declare::signature(native).as_deref(),
    Some("(entries: readonly AnimationRecordEntry[]): AnimationRecord")
  );

  {
    let engine = Engine::new(Duration::from_millis(200)).expect("test engine");
    let script = r"
      const create = natives.createManagedAnimationRecordFromEntries;
      const expected = { targetHash: 0xABCD1234, parameterHash: 0x91235678, kind: 2 };
      const record = create([expected]);
      if (!record.isValid()) return false;
      for (const args of [[], [null], [[null]], [[{...expected, kind: 5}]],
          [[{...expected, targetHash: -1}]], [[{...expected, parameterHash: 1.5}]], [Array(65537)]]) {
        try { create(...args); return false; } catch (e) {
          if (!(e instanceof TypeError || e instanceof RangeError)) return false;
        }
      }
      try { record.isValid.call({}); return false; } catch (_) {}
      return record.isValid();
    ";
    let id = engine.eval(script, None, Instant::now()).expect("run script");
    assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
  }
  assert_eq!(LIVE.load(Ordering::Relaxed), 0);
}
