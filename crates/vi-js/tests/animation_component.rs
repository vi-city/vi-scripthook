use std::{
  sync::atomic::{AtomicUsize, Ordering},
  time::{Duration, Instant},
};

use vi_js::{Engine, declare};
use vi_natives::{
  animation_component::{APPLY_VECTORS, ApplyError, EntryError, Kind, PackedEntry, set_entry_writer},
  types::Entity,
};

static WRITES: AtomicUsize = AtomicUsize::new(0);

#[test]
fn component_arrays_are_aligned_and_validated_before_the_host_write() {
  set_entry_writer(|entity, kind, entries| {
    if entity == Entity([0x8765, 0x4321]) {
      return Err(ApplyError::MissingComponent);
    }
    assert_eq!(entity.0, [0x1234, 0x5678]);
    assert!(entries.as_ptr().is_aligned());
    assert_eq!(entries.len(), 2);
    let [first, second] = [entries[0], entries[1]];
    assert_eq!((first.index(), first.channel()), (31, 1));
    assert_eq!((second.index(), second.channel()), (95, 2));
    match kind {
      Kind::Vector => assert_eq!(
        first.lanes().map(f32::to_bits),
        [1.0_f32, 2.0, 3.0, 4.0].map(f32::to_bits)
      ),
      Kind::FloatPair => assert_eq!(
        first.lanes().map(f32::to_bits),
        [1.0_f32, 2.0, 0.0, 0.0].map(f32::to_bits)
      ),
    }
    WRITES.fetch_add(1, Ordering::Relaxed);
    Ok(())
  })
  .expect("test writer");
  assert_eq!(
    PackedEntry::float_pair(32, 1, [0.0; 2]),
    Err(EntryError::Index { channel: 1, index: 32 }),
  );
  assert_eq!(
    PackedEntry::vector(0, 0, [f32::INFINITY; 4]),
    Err(EntryError::NonFinite)
  );
  let native = vi_natives::NATIVES
    .iter()
    .find(|native| native.hash == APPLY_VECTORS)
    .expect("vector native");
  assert_eq!(
    declare::signature(native).as_deref(),
    Some("(entity: Entity, entries: readonly AnimationVectorEntry[]): void"),
  );
  assert!(declare::types([native]).contains("type Entity ="));

  let engine = Engine::new(Duration::from_millis(200)).expect("start JS");
  let script = r"
    const entity = '00000000000012340000000000005678';
    const missing = '00000000000087650000000000004321';
    const pair = { index: 31, channel: 1, value: {x: 1, y: 2} };
    const vector = { ...pair, value: {x: 1, y: 2, z: 3, w: 4} };
    const floatPairs = natives.applyAnimationComponentFloatPairEntries;
    const vectors = natives.applyAnimationComponentVectorEntries;
    if (vectors(entity, [vector, {...vector, index:95, channel:2}]) !== undefined) return false;
    if (floatPairs(entity, [pair, {...pair, index:95, channel:2}]) !== undefined) return false;
    if (floatPairs(missing, []) !== undefined) return false;
    for (const call of [
      () => floatPairs(missing,[pair]),
      () => vectors(entity,[vector,{...vector,index:96,channel:2}]),
      () => vectors(entity,[{...vector,channel:4}]),
      () => vectors(entity,[pair]),
      () => floatPairs(entity,[{...pair,value:{x:1e40,y:2}}]),
      () => floatPairs(null,[pair]),
      () => floatPairs('invalid',[pair]),
    ]) {
      try { call(); return false; } catch (_) {}
    }
    return true;
  ";
  let run = engine.eval(script, None, Instant::now()).expect("run scripts");
  assert_eq!(engine.eval_result(run), Some(Ok("true".to_owned())));
  assert_eq!(WRITES.load(Ordering::Relaxed), 2);
}
