use std::{
  sync::atomic::{AtomicUsize, Ordering},
  time::{Duration, Instant},
};

use vi_js::{Engine, declare};
use vi_natives::script_field::{
  ActivityField, FieldUpdate, LivestreamField, SUBMIT_KEYED_SCRIPT_FIELD_REFERENCE, SUBMIT_SCRIPT_FIELD_REFERENCE,
  SUBMIT_UI_FIELD_REFERENCE, SUBMIT_UI_FIELD_REFERENCE_MODE_2, SubmitError, TooltipCard, UiListMode,
  set_field_id_submitter, set_livestream_submitter, set_submitter, set_tooltip_submitter,
};

static SUBMISSIONS: AtomicUsize = AtomicUsize::new(0);
static LIST_SUBMISSIONS: AtomicUsize = AtomicUsize::new(0);
static KEYED_SUBMISSIONS: AtomicUsize = AtomicUsize::new(0);
static ID_SUBMISSIONS: AtomicUsize = AtomicUsize::new(0);

#[test]
fn all_field_commands_dispatch_subscriber_identities() {
  set_field_id_submitter(|field, update| {
    let bit = match (field.keys(), update) {
      ([0x1234, 0x37AE_4D12], FieldUpdate::Value) => 1,
      ([0x5678, 0x4567], FieldUpdate::Value) => 2,
      ([0x9ABC, 0xAAAA], FieldUpdate::List(UiListMode::Added)) => 4,
      ([0x9ABC, 0xD8AD_7F65], FieldUpdate::List(UiListMode::Removed)) => 8,
      _ => panic!("unexpected subscriber identity {field:?} for {update:?}"),
    };
    assert_eq!(ID_SUBMISSIONS.fetch_or(bit, Ordering::Relaxed) & bit, 0);
    Ok(())
  })
  .expect("install host");
  let engine = Engine::new(Duration::from_millis(200)).expect("start JS");
  let script = r"
    natives.submitScriptFieldReference(0x1234, { fieldPath: [0x12345678] });
    natives.submitKeyedScriptFieldReference(0x5678, { fieldHash: 0x4567 });
    natives.submitUiFieldReference(0x9ABC, { fieldHash: 0xAAAA });
    natives.submitUiFieldReferenceMode2(0x9ABC, { fieldPath: [0xA0B0C0D0, 0xFEDCBA98] });
    const submit = natives.submitScriptFieldReference;
    for (const field of [
      {}, { fieldHash: 0 }, { fieldHash: 1, fieldPath: [1] },
      { fieldPath: [] }, { fieldPath: [0] }, { fieldPath: [1.5] },
      { fieldPath: new Array(48).fill(1) }, { fieldPath: new Uint32Array([1]) },
    ]) {
      try { submit(1, field); return false; } catch (_) {}
    }
    return true;
  ";
  let id = engine.eval(script, None, Instant::now()).expect("run JS");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
  assert_eq!(ID_SUBMISSIONS.load(Ordering::Relaxed), 15);
}

#[test]
fn keyed_notifications_require_the_live_livestream_provider_and_a_typed_field() {
  set_livestream_submitter(|key, field| {
    if key != 0x87BA_8D29 {
      return Err(SubmitError::MissingProvider);
    }
    let bit = match field {
      LivestreamField::FirstFlag => 1,
      LivestreamField::SecondFlag => 2,
      LivestreamField::State => 4,
    };
    assert_eq!(KEYED_SUBMISSIONS.fetch_or(bit, Ordering::Relaxed) & bit, 0);
    Ok(())
  })
  .expect("install host");
  let native = vi_natives::NATIVES
    .iter()
    .find(|native| native.hash == SUBMIT_KEYED_SCRIPT_FIELD_REFERENCE)
    .expect("native");
  assert_eq!(
    declare::signature(native).as_deref(),
    Some(concat!(
      "(providerKey: number, field: 0 | 1 | \"state\" | { fieldHash: number; fieldPath?: never } | ",
      "{ fieldPath: readonly [number, ...number[]]; fieldHash?: never }): void"
    ))
  );
  let engine = Engine::new(Duration::from_millis(200)).expect("start JS");
  let script = r#"
    const submit = natives.submitKeyedScriptFieldReference;
    for (const field of [0, 1, "state"]) {
      if (submit(0x87BA8D29, field) !== undefined) return false;
    }
    for (const args of [[], [1, 0], [0x87BA8D29, 0x28], [0x87BA8D29, "0"], [0x87BA8D29, new Uint8Array(8)]]) {
      try { submit(...args); return false; } catch (_) {}
    }
    return true;
  "#;
  let id = engine.eval(script, None, Instant::now()).expect("run JS");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
  assert_eq!(KEYED_SUBMISSIONS.load(Ordering::Relaxed), 7);
}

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
    Some(concat!(
      "(providerKey: number, field: 0 | 1 | { fieldHash: number; fieldPath?: never } | ",
      "{ fieldPath: readonly [number, ...number[]]; fieldHash?: never }): void"
    ))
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
      Some(concat!(
        "(providerKey: number, field: \"regular\" | \"sticky\" | { fieldHash: number; fieldPath?: never } | ",
        "{ fieldPath: readonly [number, ...number[]]; fieldHash?: never }): void"
      ))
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
