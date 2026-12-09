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
