// The stand-in checks the layout the render worker reads.
#![allow(unsafe_code)]

use std::{
  cell::Cell,
  time::{Duration, Instant},
};

use vi_js::{Engine, declare};
use vi_natives::{NATIVES, RenderRecordParameters, Vector3, commands, types::Entity};

const HASH: u64 = 0xD5FD_8059_A5AD_D7F7;
const ENTITY: [u64; 2] = [0x1234_5678_9ABC_DEF0, 0x8765_4321_0FED_CBA9];

thread_local! {
  static CALLS: Cell<usize> = const { Cell::new(0) };
}

/// # Safety
/// The caller supplies the aligned render record for this native.
unsafe fn inspect(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  assert_eq!(hash, HASH);
  assert_eq!(args.len(), 1);
  assert_eq!(args[0] % 16, 0);
  assert_eq!(ret.len(), 1);
  // SAFETY: both entry points supply 16 initialized, aligned cells that stay live through the call.
  let words = unsafe { &*(args[0] as *const [u32; 32]) };
  assert_eq!(
    &words[..8],
    &[
      0xCAFE,
      ENTITY[0] as u32,
      (ENTITY[0] >> 32) as u32,
      ENTITY[1] as u32,
      (ENTITY[1] >> 32) as u32,
      0,
      0,
      0
    ],
  );
  assert_eq!(
    &words[8..29],
    &[
      1.0f32, 2.0, 3.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 4.0, 5.0, 6.0, 0.25, 0.5, 0.75, 1.0, 2.5, 8.0
    ]
    .map(f32::to_bits)
  );
  assert_eq!(&words[29..], &[0x0100_0001, 0x00FF_0200, 0]);
  CALLS.set(CALLS.get() + 1);
  ret[0] = u64::from((-7_i32) as u32);
}

#[test]
fn render_record_passes_aligned_parameters_and_returns_the_signed_id() {
  vi_natives::set_invoker(inspect).expect("the mock is installed");
  let params = RenderRecordParameters {
    render_key: 0xCAFE,
    entity: Some(Entity(ENTITY)),
    position: Vector3::new(1.0, 2.0, 3.0),
    direction: Vector3::new(0.0, -1.0, 0.0),
    up: Vector3::new(0.0, 0.0, 1.0),
    size: Vector3::new(4.0, 5.0, 6.0),
    color: [0.25, 0.5, 0.75, 1.0],
    float_6c: 2.5,
    float_70: 8.0,
    flag_74: true,
    flag_75: false,
    flag_76: false,
    flag_77: true,
    byte_79: 2,
    byte_7a: 255,
  };
  // SAFETY: the generated wrapper invokes only the in-process mock.
  assert_eq!(unsafe { commands::create_render_record_from_parameters(&params) }, -7);
  let native = NATIVES.iter().find(|native| native.hash == HASH).unwrap();
  assert_eq!(
    declare::signature(native).as_deref(),
    Some("(parameters: RenderRecordParameters): number")
  );
  assert!(declare::types([native]).contains("entity: Entity | null"));

  let engine = Engine::new(Duration::from_millis(300)).expect("the engine starts");
  let id = engine
    .eval(
      "const params = {
       renderKey: 0xCAFE, entity: '123456789ABCDEF0876543210FEDCBA9',
       position: {x:1,y:2,z:3}, direction: {x:0,y:-1,z:0}, up: {x:0,y:0,z:1},
       size: {x:4,y:5,z:6}, color: [0.25,0.5,0.75,1], float6c: 2.5, float70: 8,
       flag74: true, flag75: false, flag76: false, flag77: true, byte79: 2, byte7a: 255
     };
     for (const patch of [{color:[0,1,2]}, {color:[0,1,2,Infinity]}, {flag74:1},
                          {byte7a:256}, {position:{x:Infinity,y:2,z:3}}, {entity:'invalid'}]) {
       let rejected = false;
       try { natives.createRenderRecordFromParameters({...params, ...patch}); }
       catch (error) { rejected = error instanceof TypeError; }
       if (!rejected) return false;
     }
     return natives.createRenderRecordFromParameters(params) === -7;",
      None,
      Instant::now(),
    )
    .expect("the code runs");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
  assert_eq!(CALLS.get(), 2);
}
