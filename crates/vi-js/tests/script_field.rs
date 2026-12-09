use std::{
  sync::atomic::{AtomicUsize, Ordering},
  time::{Duration, Instant},
};

use vi_js::{Engine, declare};
use vi_natives::script_field::{ActivityField, SUBMIT_SCRIPT_FIELD_REFERENCE, SubmitError, set_submitter};

static SUBMISSIONS: AtomicUsize = AtomicUsize::new(0);

#[test]
fn script_field_submission_accepts_only_a_registered_provider_key_and_flag() {
  set_submitter(|key, flag| {
    if key != 0xC364_B9D1 {
      return Err(SubmitError::MissingProvider);
    }
    let expected = if SUBMISSIONS.fetch_add(1, Ordering::Relaxed) == 0 {
      ActivityField::FirstFlag
    } else {
      ActivityField::SecondFlag
    };
    assert_eq!(flag, expected);
    Ok(())
  })
  .expect("install host");
  let native = vi_natives::NATIVES
    .iter()
    .find(|native| native.hash == SUBMIT_SCRIPT_FIELD_REFERENCE)
    .expect("native");
  assert_eq!(
    declare::signature(native).as_deref(),
    Some("(providerKey: number, flag: 0 | 1): void")
  );

  let engine = Engine::new(Duration::from_millis(200)).expect("start JS");
  let script = r"
    const submit = natives.submitScriptFieldReference;
    if (submit(0xC364B9D1, 0) !== undefined || submit(0xC364B9D1, 1) !== undefined) return false;
    for (const args of [
      [], [0, 0], [0xC364B9D1, 2], [0xC364B9D1, -1], [0xC364B9D1, 0.5], [0xC364B9D1, null],
      [0xC364B9D1n, 1], [new Uint8Array(16), 0], [0xDFAB, 1],
    ]) {
      try { submit(...args); return false; } catch (_) {}
    }
    return true;
  ";
  let id = engine.eval(script, None, Instant::now()).expect("run JS");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
  assert_eq!(SUBMISSIONS.load(Ordering::Relaxed), 2);
}
