// The stand-in reads packed descriptors from the callers' live storage.
#![allow(unsafe_code)]

use std::{
  cell::Cell,
  time::{Duration, Instant},
};

use vi_js::{Engine, declare};
use vi_natives::{
  DescriptorIdentity, LinkedEntriesDescriptor, NATIVES, ObjectComponentSpatialDescriptor, Vector3, commands,
  types::{Entity, Guid128, Object},
};

thread_local! {
  static CALLS: Cell<u32> = const { Cell::new(0) };
}

const OBJECT_SPATIAL_HASH: u64 = 0x1DAF_9AF0_3C1C_9880;
const GUID: [u64; 2] = [0x0807_0605_0403_0201, 0x100F_0E0D_0C0B_0A09];
const GUID_WORDS: [u32; 4] = [0x0403_0201, 0x0807_0605, 0x0C0B_0A09, 0x100F_0E0D];

/// # Safety
/// The pointer must be a live, initialized native descriptor of at least N DWORDs.
unsafe fn words<const N: usize>(pointer: u64) -> [u32; N] {
  assert_eq!(pointer % 16, 0);
  assert_ne!(pointer, 0);
  // SAFETY: the caller supplies a live descriptor of this width and alignment.
  unsafe { *(pointer as *const [u32; N]) }
}

/// # Safety
/// The call must use one of the tested native signatures and keep its inputs live.
unsafe fn inspect(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  CALLS.set(CALLS.get() + 1);
  match hash {
    0x23B6_603D_00ED_49EC => {
      assert_eq!(args.len(), 1);
      assert!(ret.is_empty());
      // SAFETY: applyLinkedEntriesForDescriptor passes a 40-byte input.
      let record = unsafe { words::<10>(args[0]) };
      assert_eq!(&record[1..5], &GUID_WORDS);
      assert_eq!(&record[5..9], &[0, 0, 0, 123]);
    }
    0x0C6D_702E_1CFE_82CE => {
      assert_eq!(args.len(), 1);
      assert_eq!(ret.len(), 1);
      // SAFETY: tryQueueDescriptorRequest passes a 40-byte input.
      let record = unsafe { words::<10>(args[0]) };
      assert_eq!(&record, &[1, 0, 0, 0, 0, 7, 0, 0x1122_3344, u32::MAX, 0x0100_0100]);
      ret[0] = 1;
    }
    0xDE06_58B8_A033_6CC0 => {
      assert_eq!(args.len(), 2);
      assert_eq!(args[0], 19);
      assert!(ret.is_empty());
      // SAFETY: setTaskSlotTargetFromDescriptor passes a 48-byte input.
      let record = unsafe { words::<12>(args[1]) };
      match record[0] {
        0 => assert_eq!(record, [0; 12]),
        1 => assert_eq!(&record[1..5], &GUID_WORDS),
        2 | 3 => assert_eq!(
          &record[8..],
          &[1.0_f32.to_bits(), (-2.0_f32).to_bits(), 3.5_f32.to_bits(), 0]
        ),
        mode => panic!("unexpected mode {mode}"),
      }
    }
    OBJECT_SPATIAL_HASH => {
      assert_eq!(args.len(), 3);
      assert!(ret.is_empty());
      assert_eq!(&args[..2], &GUID);
      assert_eq!(args[2] % 16, 8);
      // SAFETY: the two wrapper entry points keep the full 104-byte record live through the call.
      let record = unsafe { &*(args[2] as *const [u32; 26]) };
      let [a, b, c, d] = GUID_WORDS;
      assert_eq!(&record[..10], &[0, 0, 7, 0x7898_58ED, a, b, c, d, 0, 0]);
      assert_eq!(&record[10..15], &[1.0f32, 2.0, -3.0, 0.0, 12.5].map(f32::to_bits));
      assert_eq!(&record[15..19], &[c, d, a, b]);
      assert_eq!(
        &record[19..],
        &[7.5f32, 2.25, -4.0, -1.0, 2.0, 3.0, 0.0].map(f32::to_bits)
      );
    }
    _ => panic!("unexpected native {hash:016X}"),
  }
}

fn check_object_spatial(engine: &Engine) {
  let descriptor = ObjectComponentSpatialDescriptor {
    mode: 7,
    config_key: 0x7898_58ED,
    anchor: Some(Entity(GUID)),
    position: Vector3::new(1.0, 2.0, -3.0),
    secondary_entity: Some(Entity([GUID[1], GUID[0]])),
    float_38: 12.5,
    float_4c: 7.5,
    float_50: 2.25,
    float_54: -4.0,
    vector_58: Vector3::new(-1.0, 2.0, 3.0),
  };
  // SAFETY: the same stand-in reads the live Rust input without accessing the game.
  unsafe { commands::apply_object_component_spatial_descriptor(Object(GUID), &descriptor) };
  let native = NATIVES
    .iter()
    .find(|native| native.hash == OBJECT_SPATIAL_HASH)
    .expect("the native is generated");
  assert_eq!(
    declare::signature(native).as_deref(),
    Some("(object: GameObject | null, descriptor: ObjectComponentSpatialDescriptor): void")
  );
  assert!(declare::types([native]).contains("secondaryEntity: Entity | null"));

  let source = "
    const object = '0807060504030201100f0e0d0c0b0a09';
    const descriptor = {
      mode:7, configKey:0x789858ed, anchor:object, position:{x:1,y:2,z:-3},
      secondaryEntity:'100f0e0d0c0b0a090807060504030201',
      float38:12.5, float4c:7.5, float50:2.25, float54:-4, vector58:{x:-1,y:2,z:3}
    };
    for (const patch of [{mode:256}, {anchor:'x'}, {float38:Infinity}, {vector58:{x:NaN,y:2,z:3}}]) {
      let rejected = false;
      try { natives.applyObjectComponentSpatialDescriptor(object, {...descriptor,...patch}); }
      catch (error) { rejected = error instanceof TypeError; }
      if (!rejected) return false;
    }
    return natives.applyObjectComponentSpatialDescriptor(object, descriptor) === undefined;";
  let id = engine.eval(source, None, Instant::now()).expect("the code runs");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
}

#[test]
fn native_descriptors_pack_guid_volume_and_aligned_task_targets() {
  vi_natives::set_invoker(inspect).expect("the mock is installed");
  // SAFETY: this process uses the stand-in above, and the descriptor has no borrowed storage.
  unsafe {
    commands::apply_linked_entries_for_descriptor(&LinkedEntriesDescriptor {
      descriptor: DescriptorIdentity {
        guid: Guid128(GUID),
        registry_id: 0,
      },
      linked_key: 123,
    });
  }
  let engine = Engine::new(Duration::from_millis(300)).expect("the engine starts");
  let id = engine
    .eval(
      "const guid = '0807060504030201100f0e0d0c0b0a09';
       const slot = natives.setTaskSlotTargetFromDescriptor;
       const position = {x:1, y:-2, z:3.5};
       const request = {
         descriptor:{guid:null, registryId:7}, mode:1, dword24:0,
         volume:'0000000011223344', dword32:-1, flags:[false,true,false,true]
       };
       for (const invalid of [
         () => slot(19, {mode:4, position}),
         () => slot(19, {mode:1, entity:null}),
         () => slot(19, {mode:2}),
         () => natives.tryQueueDescriptorRequest({...request, flags:[0,1,0,1]}),
         () => natives.applyLinkedEntriesForDescriptor({descriptor:{guid:'x',registryId:0},linkedKey:123})
       ]) {
         let rejected = false;
         try { invalid(); } catch (error) { rejected = error instanceof TypeError; }
         if (!rejected) return false;
       }
       natives.applyLinkedEntriesForDescriptor({descriptor:{guid,registryId:0},linkedKey:123});
       if (!natives.tryQueueDescriptorRequest(request)) return false;
       slot(19, {mode:0});
       slot(19, {mode:1, entity:guid});
       slot(19, {mode:2, position});
       slot(19, {mode:3, position});
       return true;",
      None,
      Instant::now(),
    )
    .expect("the code runs");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
  assert_eq!(CALLS.get(), 7);
  check_object_spatial(&engine);
  assert_eq!(CALLS.get(), 9);
}
