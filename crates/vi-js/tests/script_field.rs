use std::{
  sync::atomic::{AtomicUsize, Ordering},
  time::{Duration, Instant},
};

use vi_js::{Engine, declare};
use vi_natives::script_field::{
  ActivityField, SUBMIT_SCRIPT_FIELD_REFERENCE, SUBMIT_UI_FIELD_REFERENCE, SUBMIT_UI_FIELD_REFERENCE_MODE_2,
  SubmitError, TooltipCard, UiListMode, set_submitter, set_tooltip_submitter,
};

static SUBMISSIONS: AtomicUsize = AtomicUsize::new(0);
static LIST_SUBMISSIONS: AtomicUsize = AtomicUsize::new(0);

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

#[test]
fn tooltip_notifications_send_both_list_modes_and_card_variants() {
  set_tooltip_submitter(|key, mode, card| {
    if key != 0xE136_B659 {
      return Err(SubmitError::MissingProvider);
    }
    let bit = match (mode, card) {
      (UiListMode::Added, TooltipCard::Regular) => 1,
      (UiListMode::Added, TooltipCard::Sticky) => 2,
      (UiListMode::Removed, TooltipCard::Regular) => 4,
      (UiListMode::Removed, TooltipCard::Sticky) => 8,
    };
    assert_eq!(LIST_SUBMISSIONS.fetch_or(bit, Ordering::Relaxed) & bit, 0);
    Ok(())
  })
  .expect("install host");
  for hash in [SUBMIT_UI_FIELD_REFERENCE, SUBMIT_UI_FIELD_REFERENCE_MODE_2] {
    let native = vi_natives::NATIVES
      .iter()
      .find(|native| native.hash == hash)
      .expect("native");
    assert_eq!(
      declare::signature(native).as_deref(),
      Some("(providerKey: number, card: \"regular\" | \"sticky\"): void")
    );
  }

  let engine = Engine::new(Duration::from_millis(200)).expect("start JS");
  let script = r#"
    for (const submit of [natives.submitUiFieldReference, natives.submitUiFieldReferenceMode2]) {
      for (const card of ["regular", "sticky"]) {
        if (submit(0xE136B659, card) !== undefined) return false;
      }
      for (const args of [[], [0xE136B659, 0], [0xE136B659, "bad"], [0xE136B659, null], [1, "regular"]]) {
        try { submit(...args); return false; } catch (_) {}
      }
    }
    return true;
  "#;
  let id = engine.eval(script, None, Instant::now()).expect("run JS");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
  assert_eq!(LIST_SUBMISSIONS.load(Ordering::Relaxed), 15);
}
