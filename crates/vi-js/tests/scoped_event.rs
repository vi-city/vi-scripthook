use std::time::{Duration, Instant};

use vi_js::{Engine, declare};
use vi_natives::scoped_event::{ADVANCE_EVENT_CURSOR, EventTypes, ReadError, set_reader};

fn read(category: u32, cursor: u32, capacity: u32) -> Result<EventTypes, ReadError> {
  if category == 8 {
    return Err(ReadError::StaleList);
  }
  let hashes = [0x1020_3456, 0xFABC_0123, 0x0101_1120];
  let begin = (cursor as usize).min(hashes.len());
  let end = begin.saturating_add(capacity as usize).min(hashes.len());
  Ok(EventTypes {
    has_more: end < hashes.len(),
    cursor: cursor + (end - begin) as u32,
    hashes: hashes[begin..end].to_vec(),
  })
}

#[test]
fn scoped_event_cursor_returns_only_written_hashes_and_rejects_bad_arguments() {
  set_reader(read).expect("test event reader");
  let native = vi_natives::NATIVES
    .iter()
    .find(|entry| entry.hash == ADVANCE_EVENT_CURSOR)
    .expect("event cursor prototype");
  assert_eq!(
    declare::signature(native).as_deref(),
    Some(
      "(eventCategory: number, cursor: number, capacity: number): [hasMore: boolean, cursor: number, eventTypes: Uint32Array]"
    )
  );

  let engine = Engine::new(Duration::from_millis(200)).expect("test engine");
  let script = r"
    const next = natives.tryAdvanceScopedEntryCursor;
    const [more, cursor, hashes] = next(0, 0, 2);
    if (!more || cursor !== 2 || !(hashes instanceof Uint32Array) ||
        hashes.length !== 2 || hashes[0] !== 0x10203456 || hashes[1] !== 0xFABC0123) return false;
    const [done, end, tail] = next(0, cursor, 4294967295);
    if (done || end !== 3 || tail.length !== 1 || tail[0] !== 0x01011120) return false;
    const [paused, same, empty] = next(0, 0, 0);
    if (!paused || same !== 0 || empty.length !== 0) return false;
    for (const args of [[0, -1, 2], [0, 1.5, 2], [0, 1n, 1], [0, 0, 4294967296], [0, 0]]) {
      try { next(...args); return false; } catch (error) {
        if (!(error instanceof TypeError)) return false;
      }
    }
    try { next(9, 0, 1); return false; } catch (error) {
      if (!error.message.includes('category')) return false;
    }
    try { next(8, 0, 1); return false; } catch (error) {
      if (!error.message.includes('no longer valid')) return false;
    }
    return true;
  ";
  let id = engine.eval(script, None, Instant::now()).expect("run script");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
}

#[test]
fn scoped_event_registration_and_preparation_only_forward_valid_categories() {
  use std::sync::atomic::{AtomicUsize, Ordering};

  static CALLS: AtomicUsize = AtomicUsize::new(0);
  vi_natives::set_invoker(|hash, args, ret| {
    match hash {
      0xC148_E399_94ED_217E => {
        assert_eq!(args, [4, 0xA50E_1864]);
        assert!(ret.is_empty());
      }
      0x4566_E7F7_29CA_9638 => {
        assert_eq!(args, [4]);
        ret[0] = 3;
      }
      _ => panic!("unexpected call"),
    }
    CALLS.fetch_add(1, Ordering::Relaxed);
  })
  .expect("test invoker");
  let engine = Engine::new(Duration::from_millis(200)).expect("test engine");
  let script = r"
    const subscribe = natives.registerScriptEventSubscription;
    const prepare = natives.getCurrentScriptContextIndexedValue;
    for (const category of [-1, 9, 1.5]) {
      for (const call of [() => subscribe(category, 0xA50E1864), () => prepare(category)]) {
        try { call(); return false; } catch (error) {
          if (!error.message.includes('eventCategory') && !error.message.includes('Event category')) return false;
        }
      }
    }
    subscribe(4, 0xA50E1864);
    return prepare(4) === 3;
  ";
  let id = engine.eval(script, None, Instant::now()).expect("run script");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
  assert_eq!(CALLS.load(Ordering::Relaxed), 2);
}

#[test]
fn scoped_event_dispatch_returns_owned_bytes_and_typed_references() {
  use vi_natives::scoped_event::{DispatchResult, EventPayload, EventReference, ReferenceValue, set_dispatcher};

  set_dispatcher(|category, index| {
    if category != 0 {
      return Err(ReadError::UnverifiedEvent {
        category,
        event_hash: 0x1234_ABCD,
        vtable_rva: 0x654_3210,
        serializer_rva: 0x234_5678,
      });
    }
    let payload = match index {
      0 => Some(EventPayload {
        bytes: vec![0xAB; 4],
        reference: None,
      }),
      1 => Some(EventPayload {
        bytes: vec![0; 24],
        reference: Some(EventReference {
          offset: 16,
          value: Some(ReferenceValue::Qwords(vec![u64::MAX, 42])),
        }),
      }),
      2 => Some(EventPayload {
        bytes: vec![0; 8],
        reference: Some(EventReference {
          offset: 0,
          value: Some(ReferenceValue::Text("Objective".into())),
        }),
      }),
      _ => None,
    };
    Ok(DispatchResult {
      status: match index {
        3 => 5,
        5 => 3,
        _ => 0,
      },
      payload,
    })
  })
  .expect("test serializer");
  let engine = Engine::new(Duration::from_millis(200)).expect("test engine");
  let script = r"
    const read = natives.dispatchScopedScriptOperation;
    const [ok, data] = read(0, 0);
    if (ok !== 0 || !(data.bytes instanceof Uint8Array) || data.bytes.join(',') !== '171,171,171,171' ||
        data.reference !== null) return false;
    const [packet, fields] = read(0, 1);
    if (packet !== 0 || fields.reference.offset !== 16 ||
        !(fields.reference.value instanceof BigUint64Array) || fields.reference.value[0] !== 18446744073709551615n ||
        fields.reference.value[1] !== 42n || fields.bytes.some(byte => byte !== 0)) return false;
    const [printed, text] = read(0, 2);
    if (printed !== 0 || text.reference.value !== 'Objective') return false;
    const [missing, absent] = read(0, 3);
    if (missing !== 5 || absent !== null) return false;
    const [empty, unwritten] = read(0, 4);
    if (empty !== 0 || unwritten !== null) return false;
    const [skipped, noPayload] = read(0, 5);
    if (skipped !== 3 || noPayload !== null) return false;
    try { read(1, 0); } catch (error) {
      return ['layout', 'category 1', 'type 0x1234ABCD', 'vtable RVA 0x06543210',
        'serializer RVA 0x02345678'].every(part => error.message.includes(part));
    }
    return false;
  ";
  let id = engine.eval(script, None, Instant::now()).expect("run script");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
}

#[test]
fn scoped_event_enqueue_checks_the_exact_untraced_record_before_crossing_the_host() {
  use std::sync::atomic::{AtomicUsize, Ordering};

  use vi_natives::scoped_event::{ENQUEUE_TYPED_EVENT, set_enqueuer};

  static CALLS: AtomicUsize = AtomicUsize::new(0);
  set_enqueuer(|hash, bytes| {
    assert_eq!(bytes[0], 42);
    match hash {
      0xA50E_1864 => assert_eq!(bytes.len(), 8),
      0xF803_9F1E => assert_eq!(bytes.len(), 28),
      _ => panic!("unexpected event type"),
    }
    assert_eq!(bytes[bytes.len() - 1], 73);
    CALLS.fetch_add(1, Ordering::Relaxed);
    Ok(())
  })
  .expect("test event queue");
  let info = vi_natives::NATIVES
    .iter()
    .find(|entry| entry.hash == ENQUEUE_TYPED_EVENT)
    .expect("typed event prototype");
  assert_eq!(
    declare::signature(info).as_deref(),
    Some("(eventTypeHash: number, payload: Uint8Array): void")
  );
  let engine = Engine::new(Duration::from_millis(200)).expect("test engine");
  let script = r"
    const queue = natives.dispatchTypedEventToTarget;
    for (const [type, length] of [[0xA50E1864, 8], [0xF8039F1E, 28]]) {
      const payload = new Uint8Array(length);
      payload[0] = 42;
      payload[length - 1] = 73;
      if (queue(type, payload) !== undefined) return false;
    }
    for (const [type, bytes] of [[0xA50E1864, new Uint8Array(7)], [0xF8039F1E, new Uint8Array(29)],
        [0x9844A6ED, new Uint8Array(16)], [0xA50E1864, new Uint32Array(2)], [0xA50E1864, []]]) {
      try { queue(type, bytes); return false; } catch (e) {
        if (!e.message) return false;
      }
    }
    return true;
  ";
  let id = engine.eval(script, None, Instant::now()).expect("run script");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
  assert_eq!(CALLS.load(Ordering::Relaxed), 2);
}
#[test]
fn network_script_event_checks_type_and_exact_payload_length() {
  use vi_natives::scoped_event::{TRIGGER_NETWORK_SCRIPT_EVENT, set_network_event_enqueuer};

  set_network_event_enqueuer(|hash, bytes| {
    match hash {
      0x0225_0B3D => assert_eq!(bytes, [1, 2, 3, 4]),
      0x484F_7D53 => {
        assert_eq!(bytes.len(), 220);
        assert!(bytes.iter().all(|&byte| byte == 5));
      }
      _ => panic!("unchecked event {hash:#X} crossed the bridge"),
    }
    Ok(())
  })
  .expect("install network event host");
  let native = vi_natives::NATIVES
    .iter()
    .find(|native| native.hash == TRIGGER_NETWORK_SCRIPT_EVENT)
    .expect("network event native");
  assert_eq!(
    vi_js::declare::signature(native).as_deref(),
    Some("(eventTypeHash: number, payload: Uint8Array): void")
  );
  let engine = Engine::new(Duration::from_millis(200)).expect("start JS");
  let script = r"
    const send = natives.triggerNetworkScriptEvent;
    if (send(0x02250B3D, new Uint8Array([1, 2, 3, 4])) !== undefined) return false;
    if (send(0x484F7D53, new Uint8Array(220).fill(5)) !== undefined) return false;
    for (const args of [
      [0x02250B3D, new Uint8Array(3)], [0x484F7D53, new Uint8Array(221)],
      [0xA50E1864, new Uint8Array(8)], [0, new Uint8Array(4)], [0x02250B3D, [1, 2, 3, 4]],
    ]) {
      try { send(...args); return false; } catch (_) {}
    }
    return true;
  ";
  let id = engine.eval(script, None, Instant::now()).expect("run JS");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
}
