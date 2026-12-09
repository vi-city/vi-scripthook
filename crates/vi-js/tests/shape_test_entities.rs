// The stand-in reads the inline Entity list while the generated native call keeps it live.
#![allow(unsafe_code)]

use std::{
  cell::Cell,
  time::{Duration, Instant},
};

use vi_js::Engine;
use vi_natives::{ShapeTestEntityList, Vector3, commands, types::Entity};

const FIRST: [u64; 2] = [0x1122_3344_5566_7788, 0xAA99_8877_6655_4433];
const SECOND: [u64; 2] = [0x7777_AAAA_CCCC_EEEE, 0x0123_4567_89AB_CDEF];

thread_local! {
  static CALLS: Cell<usize> = const { Cell::new(0) };
}

/// # Safety
/// The generated wrapper or bridge must provide the live list and the ten native argument cells.
unsafe fn inspect_list(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  assert_eq!(hash, 0x5084_2C30_0C43_409C);
  assert_eq!(args.len(), 10);
  assert_eq!(ret.len(), 1);
  assert_eq!(&args[..2], &Vector3::new(1.0, 2.0, 3.0).to_cells());
  assert_eq!(&args[2..4], &Vector3::new(4.0, 5.0, 6.0).to_cells());
  assert_eq!(&args[4..6], &Vector3::new(0.0, 0.0, 90.0).to_cells());
  assert_eq!(&args[7..], &[3, 0x2256, 1]);
  let header = args[6] as *const u32;
  assert!(!header.is_null());
  // SAFETY: every call supplies a live list header, including calls with no entities.
  let count = unsafe { header.add(3).read() };
  // SAFETY: the 0x28-byte header includes the stride at +0x10.
  assert_eq!(unsafe { header.add(4).read() }, 16);
  if count != 0 {
    assert_eq!(count, 2);
    // SAFETY: the live list contains the two handles immediately after the header.
    let entities = unsafe { header.add(10).cast::<[[u64; 2]; 2]>().read() };
    assert_eq!(entities, [FIRST, SECOND]);
  }
  CALLS.set(CALLS.get() + 1);
  ret[0] = u64::from(count) + 75;
}

#[test]
fn shape_test_entities_pack_inline_handles_and_a_nonnull_empty_list() {
  vi_natives::set_invoker(inspect_list).expect("the mock is installed");
  let entities = ShapeTestEntityList::new(&[Entity(FIRST), Entity(SECOND)]).expect("the list can be built");
  // SAFETY: the stand-in only reads the initialized vectors and owned list.
  let id = unsafe {
    commands::start_shape_test_box_with_ignored_entities(
      Vector3::new(1.0, 2.0, 3.0),
      Vector3::new(4.0, 5.0, 6.0),
      Vector3::new(0.0, 0.0, 90.0),
      &entities,
      3,
      0x2256,
      1,
    )
  };
  assert_eq!(id.0, [77]);

  let engine = Engine::new(Duration::from_millis(300)).expect("the engine starts");
  let id = engine
    .eval(
      "const start = ignored => natives.startShapeTestBoxWithIgnoredEntities(
         {x:1,y:2,z:3}, {x:4,y:5,z:6}, {x:0,y:0,z:90}, ignored, 3, 0x2256, 1
       );
       for (const invalid of [null, '1122334455667788AA99887766554433', ['invalid'], [null], new Array(1)]) {
         let rejected = false;
         try { start(invalid); } catch (error) { rejected = error instanceof TypeError; }
         if (!rejected) return false;
       }
       return start(['1122334455667788AA99887766554433', '7777AAAACCCCEEEE0123456789ABCDEF']) === '000000000000004D' &&
         start([]) === '000000000000004B';",
      None,
      Instant::now(),
    )
    .expect("the code runs");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
  assert_eq!(CALLS.get(), 3);
}
