// The mock writes through the output pointers just as the ground query's handler does.
#![allow(unsafe_code)]

use std::time::{Duration, Instant};

use vi_js::Engine;
use vi_natives::{Vector3, commands};

unsafe fn ground_handler(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  assert_eq!(hash, 0x9CE6_1954_D5D6_3565);
  assert_eq!(args.len(), 4);
  // The game stores the normal with `vmovaps`, which faults at any other address.
  assert_eq!(args[3] % 16, 0);
  // SAFETY: both callers reserve a float and an aligned vector behind the two pointers.
  unsafe {
    *(args[2] as *mut f32) = 9.5;
    *(args[3] as *mut Vector3) = Vector3::new(0.0, 0.25, 1.0);
  }
  ret[0] = 1;
}

#[test]
fn a_vector_behind_a_reference_is_aligned_for_both_callers() {
  vi_natives::set_invoker(ground_handler).expect("the mock is installed");

  let (mut height, mut normal) = (0.0, Vector3::default());
  // SAFETY: this process uses the mock handler above, which writes a float and a vector.
  assert!(unsafe {
    commands::get_ground_z_and_normal_for_3d_coord(Vector3::new(1.0, 2.0, 3.0), &mut height, &mut normal)
  });
  assert_eq!((height, normal), (9.5, Vector3::new(0.0, 0.25, 1.0)));

  let engine = Engine::new(Duration::from_millis(200)).expect("the engine starts");
  let id = engine
    .eval(
      "const [found, height, normal] = natives.getGroundZAndNormalFor3dCoord({ x: 1, y: 2, z: 3 });
       return found && height === 9.5 && normal.y === 0.25 && normal.z === 1;",
      None,
      Instant::now(),
    )
    .expect("the code compiles");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
}
