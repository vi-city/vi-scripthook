//! `unsafe`: the stand-in reads the typed query and its filter arrays while the bridge owns them.

#![allow(unsafe_code)]

use std::{
  cell::Cell,
  time::{Duration, Instant},
};

use vi_js::{Engine, declare};
use vi_natives::{SUBMIT_SPATIAL_RECORD_QUERY, SpatialRecordQuery, SpatialVolumeError};

thread_local! {
  static FILTERS_VALIDATED: Cell<bool> = const { Cell::new(false) };
  static CALLS: Cell<usize> = const { Cell::new(0) };
}

fn scope(query: &SpatialRecordQuery, call: &mut dyn FnMut()) -> Result<(), SpatialVolumeError> {
  for volume in query.volumes() {
    if !matches!(volume.0[0], 0x101 | 0x201 | 0x301) {
      return Err(SpatialVolumeError::InvalidHandle(volume));
    }
  }
  FILTERS_VALIDATED.set(true);
  call();
  FILTERS_VALIDATED.set(false);
  Ok(())
}

unsafe fn invoke(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  assert_eq!(hash, SUBMIT_SPATIAL_RECORD_QUERY);
  let [address] = *args else {
    panic!("expected one query pointer")
  };
  assert_eq!(address % 16, 0);
  // SAFETY: the bridge keeps the full aligned query and its nested arrays alive through this call.
  let query = unsafe { &*(address as *const [u64; 24]) };
  assert_eq!(query[0], u64::from(u32::MAX));
  assert_eq!(query[2] as u32, 5.0f32.to_bits());
  assert_eq!(query[3] as u32, 7.0f32.to_bits());
  assert_eq!(query[5] as u32, 100);
  if FILTERS_VALIDATED.get() {
    assert_eq!((query[4] >> 32) as u32, 45.0f32.to_bits());
    // SAFETY: the stand-in receives two requirements (three DWORDs each) and one preference (four DWORDs).
    let (requirements, preferences) = unsafe { (&*(query[12] as *const [u64; 8]), &*(query[13] as *const [u64; 7])) };
    assert_eq!(requirements, &[0, 2, 12, 0, 0, 0x101 << 32, 1, 0x201]);
    assert_eq!(
      preferences,
      &[0, 1, 16, 0, 0, 0x301 << 32, u64::from(0.75f32.to_bits()) << 32]
    );
    ret[0] = 22;
  } else {
    assert_eq!((query[4] >> 32) as u32, 100.0f32.to_bits());
    assert_eq!(&query[12..14], &[0, 0]);
    assert_eq!(query[18], 0x0000_0004_0008_0058);
    ret[0] = 11;
  }
  CALLS.set(CALLS.get() + 1);
}

#[test]
fn spatial_record_query_packs_borrowed_filters_after_validation() {
  vi_natives::set_invoker(invoke).expect("test invoker");
  // SAFETY: the stand-in scope authorizes only the live volume IDs it simulates.
  unsafe { vi_natives::set_spatial_volume_scope(scope) }.expect("test volume scope");
  let native = vi_natives::NATIVES
    .iter()
    .find(|native| native.hash == SUBMIT_SPATIAL_RECORD_QUERY)
    .unwrap();
  assert_eq!(
    declare::signature(native).as_deref(),
    Some("(parameters: SpatialRecordQuery): number")
  );
  assert!(declare::types([native]).contains("type VolumeHandle ="));
  let engine = Engine::new(Duration::from_millis(200)).expect("engine");
  let id = engine
    .eval(
      "const call = natives.submitSpatialRecordQuery;
     const position = { x: 5, y: 6, z: 7 };
     if (call({position}) !== 11) return false;
     const volumeRequirements = [
       {volume:'0000000000000101', flag8:true}, {volume:'0000000000000201'}
     ];
     const volumePreferences = [{volume:'0000000000000301', weight:0.75}];
     if (call({position, radius:45, volumeRequirements, volumePreferences}) !== 22) return false;
     for (const data of [{radius:Infinity}, {maxResults:65536}, {options120:[true, false]},
         {volumePreferences:[{volume:'0000000000000301'}]},
         {volumeRequirements:[{volume:'0000000100000101'}]}]) {
       try { call({position, ...data}); return false; } catch (error) {
         if (!(error instanceof TypeError)) return false;
       }
     }
     try { call({position, volumeRequirements:[{volume:'0000000000000401'}]}); }
     catch (error) { return error.message.includes('Invalid spatial record volume'); }
     return false;",
      None,
      Instant::now(),
    )
    .expect("query script runs");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
  assert_eq!(CALLS.get(), 2);
  assert!(!FILTERS_VALIDATED.get());
}
