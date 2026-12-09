use std::time::{Duration, Instant};

use vi_js::{Engine, declare};
use vi_natives::script_table::{self, COPY_SCRIPT_TABLE_ENTRY, COPY_SCRIPT_TABLE_ENTRY_IF_AVAILABLE, CopyError};

fn read(table: u64, index: u32, component: u64) -> Result<Option<Vec<u8>>, CopyError> {
  if component == 1 {
    return Err(CopyError::UnsupportedComponent);
  }
  Ok((table == 0x1234_0056_789A_BCDE && index == 2 && component == 0xD461_54AA_8853_88E2).then(|| vec![0x34, 0, 0x56]))
}

#[test]
fn script_table_snapshots_are_typed_and_distinguish_missing_from_unsupported() {
  script_table::set_reader(read).expect("register test reader");
  for (hash, result) in [
    (COPY_SCRIPT_TABLE_ENTRY, "Uint8Array"),
    (COPY_SCRIPT_TABLE_ENTRY_IF_AVAILABLE, "Uint8Array | null"),
  ] {
    let info = vi_natives::NATIVES
      .iter()
      .find(|info| info.hash == hash)
      .expect("catalog entry");
    assert_eq!(
      declare::signature(info),
      Some(format!(
        "(tableKey: bigint, index: number, componentHash: bigint): {result}"
      ))
    );
  }

  let engine = Engine::new(Duration::from_millis(200)).expect("test engine");
  let script = r"
    const key = 0x12340056789abcden, component = 0xd46154aa885388e2n;
    const copy = natives.copyScriptTableEntry, tryCopy = natives.copyScriptTableEntryIfAvailable;
    const bytes = copy(key, 2, component);
    if (!(bytes instanceof Uint8Array) || bytes.join(',') !== '52,0,86') return false;
    bytes[0] = 99;
    if (tryCopy(key, 2, component)[0] !== 52 || tryCopy(key, 3, component) !== null) return false;
    try { copy(key, 3, component); return false; } catch (e) {
      if (!e.message.includes('key, component or index')) return false;
    }
    try { tryCopy(key, 2, 1n); return false; } catch (e) {
      if (!e.message.includes('plain bytes')) return false;
    }
    for (const args of [
      [1, 2, component], [-1n, 2, component], [key + (1n << 64n), 2, component],
      [key, -1, component], [key, 2.5, component], [key, 2147483648, component],
      [key, 2, component + (1n << 64n)], [key, 2], [key, 2, component, 3]
    ]) {
      try { tryCopy(...args); return false; } catch (e) {
        if (!(e instanceof TypeError)) return false;
      }
    }
    return true;
  ";
  let id = engine.eval(script, None, Instant::now()).expect("test script");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
}
