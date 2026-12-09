// The stand-in checks layouts with special alignment requirements.
#![allow(unsafe_code)]

use std::{
  cell::Cell,
  time::{Duration, Instant},
};

use vi_js::{Engine, declare};
use vi_natives::{
  AttachmentBone, AttachmentRotationOrder, NATIVES, PhysicalAttachmentParameters, RenderRecordParameters, Vector3,
  commands, types::Entity,
};

const ATTACH_HASH: u64 = 0x5E9B_CB7E_49D6_5BC3;
const HASH: u64 = 0xD5FD_8059_A5AD_D7F7;
const ENTITY: [u64; 2] = [0x1234_5678_9ABC_DEF0, 0x8765_4321_0FED_CBA9];

thread_local! {
  static CALLS: Cell<usize> = const { Cell::new(0) };
}

/// # Safety
/// The caller supplies the aligned render record for this native.
unsafe fn inspect(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  if hash == ATTACH_HASH {
    inspect_attachment(args, ret);
    return;
  }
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

fn inspect_attachment(args: &[u64], ret: &[u64]) {
  assert!(ret.is_empty());
  assert_eq!(&args[..2], &ENTITY);
  let address = args[2] as *const u64;
  assert_eq!(args[2] % 16, 8);
  // SAFETY: both entry points supply a live 96-byte record and a descriptor with a size word at +0x70.
  let (words, size) = unsafe {
    let words = &*address.cast::<[u64; 12]>();
    (words, *((words[0] as *const u16).add(56)))
  };
  assert_eq!(size, 96);
  assert_eq!(&words[1..3], &ENTITY);
  assert_eq!(&words[3..5], &Vector3::new(1.0, 2.0, 3.0).to_cells());
  assert_eq!(&words[5..7], &Vector3::new(15.0, 0.0, -45.0).to_cells());
  assert_eq!(&words[7..9], &Vector3::new(2.0, -1.0, 0.0).to_cells());
  assert_eq!(words[9], (5 << 32) | u64::from(u32::MAX));
  assert_eq!(words[10], (u64::from(f32::INFINITY.to_bits()) << 32) | 17);
  assert_eq!(words[11], 0x1122_3344_5566_7788);
  CALLS.set(CALLS.get() + 1);
}

fn check_attachment(engine: &Engine) {
  let parameters = PhysicalAttachmentParameters {
    parent: Some(Entity(ENTITY)),
    parent_offset: Vector3::new(1.0, 2.0, 3.0),
    rotation: Vector3::new(15.0, 0.0, -45.0),
    entity_offset: Vector3::new(2.0, -1.0, 0.0),
    parent_bone: AttachmentBone::new(-1).expect("the root index is valid"),
    rotation_order: AttachmentRotationOrder::new(5).expect("order 5 is valid"),
    entity_bone: AttachmentBone::new(17).expect("a nonnegative index is valid"),
    float_54: f32::INFINITY,
    word_58: 0x5566_7788,
    word_5c: 0x1122_3344,
  };
  // SAFETY: the wrapper uses the in-process mock and all referenced cells live through the call.
  unsafe { commands::attach_entity_to_entity_physically(Entity(ENTITY), &parameters) };
  let native = NATIVES
    .iter()
    .find(|native| native.hash == ATTACH_HASH)
    .expect("the attachment native is generated");
  assert_eq!(
    declare::signature(native).as_deref(),
    Some("(entity: Entity | null, parameters: PhysicalAttachmentParameters): void")
  );
  assert!(declare::types([native]).contains("rotationOrder: 0 | 1 | 2 | 3 | 4 | 5"));

  let id = engine
    .eval(
      "const entity = '123456789ABCDEF0876543210FEDCBA9';
     const params = {
       parent: entity, parentOffset: {x:1,y:2,z:3}, rotation: {x:15,y:0,z:-45}, entityOffset: {x:2,y:-1,z:0},
       parentBone: -1, rotationOrder: 5, entityBone: 17, float54: Infinity, word58: 0x55667788, word5c: 0x11223344
     };
     for (const patch of [{parentBone:-2}, {entityBone:2147483648}, {rotationOrder:6}, {rotationOrder:2.5},
                          {rotation:{x:Infinity,y:0,z:0}}, {float54:1e100}]) {
       let rejected = false;
       try { natives.attachEntityToEntityPhysically(entity, {...params, ...patch}); }
       catch (error) { rejected = error instanceof TypeError; }
       if (!rejected) return false;
     }
     return natives.attachEntityToEntityPhysically(entity, params) === undefined;",
      None,
      Instant::now(),
    )
    .expect("the code runs");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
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
  check_attachment(&engine);
  assert_eq!(CALLS.get(), 4);
}
