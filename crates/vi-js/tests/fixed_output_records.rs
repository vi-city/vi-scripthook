// The mock copies each native's fixed output record into the bridge's destination.
#![allow(unsafe_code)]

use std::time::{Duration, Instant};

use vi_js::Engine;
use vi_natives::{Vector3, WorldSample, commands, types::Guid128};

unsafe fn record_handler(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  match hash {
    0xE888_11CD_02DE_54CE => {
      assert_eq!(args.len(), 2);
      if args[0] == 2 {
        ret[0] = 1;
        return;
      }
      assert_eq!(args[0], 1);
      let [xy, zw] = Vector3::new(1.25, -2.5, 3.75).to_cells();
      let mut record = [0xA5_u8; 52];
      record[16..24].copy_from_slice(&xy.to_le_bytes());
      record[24..32].copy_from_slice(&zw.to_le_bytes());
      record[36..40].copy_from_slice(&0x9234_5678_u32.to_le_bytes());
      // SAFETY: the bridge reserves at least 52 writable bytes for the keyed record.
      unsafe { std::ptr::copy_nonoverlapping(record.as_ptr(), args[1] as *mut u8, record.len()) };
    }
    0x0D80_86C8_6FDC_8EFC => {
      assert_eq!(args.len(), 2);
      if args[0] == 0 {
        ret[0] = 0;
        return;
      }
      assert_eq!(args[0], 42);
      let header = u64::from(0x9847_50E7_u32) | (u64::from((-17_i32) as u32) << 32);
      // SAFETY: the bridge reserves three writable cells for the queue message.
      unsafe { *(args[1] as *mut [u64; 3]) = [header, 0x11, 0x22] };
    }
    0x8F3A_432B_AA08_CFCE => {
      assert_eq!(args.len(), 1);
      let first = u64::from((-7_i32) as u32) | (120_u64 << 32);
      // SAFETY: the bridge supplies all three writable shared state cells.
      unsafe { *(args[0] as *mut [u64; 3]) = [first, 72, u64::MAX] };
    }
    0xB4FC_8C80_A0C0_7ECD => {
      assert_eq!(args.len(), 3);
      assert_eq!(args[0], 1);
      if args[1] == 0 {
        ret[0] = 0;
        return;
      }
      assert_eq!(args[1], 2);
      // SAFETY: the generated wrapper and bridge both supply 16 writable GUID bytes.
      unsafe { *(args[2] as *mut [u64; 2]) = [0x1122_3344_5566_7788, 0x99AA_BBCC_DDEE_FF00] };
    }
    0xFCFD_91BD_6D03_E398 => {
      assert_eq!(args.len(), 3);
      assert_eq!(args[2] % 16, 8);
      if args[..2] == [0, 0] {
        ret[0] = 0;
        return;
      }
      assert_eq!(&args[..2], &Vector3::new(1.0, 2.0, 3.0).to_cells());
      let [xy, zw] = Vector3::new(17.0, -9.0, 22.0).to_cells();
      let destination = args[2] as *mut u8;
      // SAFETY: the wrapper reserves 28 writable bytes and aligns the vector at destination + 8.
      unsafe {
        destination.add(8).cast::<[u64; 2]>().write([xy, zw]);
        destination.add(24).cast::<f32>().write(135.0);
      }
    }
    _ => panic!("unexpected command {hash:016X}"),
  }
  ret[0] = 1;
}

#[test]
fn fixed_output_records_decode_checked_fields_and_config_guid() {
  vi_natives::set_invoker(record_handler).expect("the mock is installed");
  let mut guid = Guid128([u64::MAX; 2]);
  let mut sample = WorldSample::default();
  // SAFETY: this process uses the mock handler above.
  unsafe {
    assert!(commands::try_get_game_config_16_byte_value(1, 2, &mut guid));
    assert_eq!(guid.0, [0x1122_3344_5566_7788, 0x99AA_BBCC_DDEE_FF00]);
    assert!(!commands::try_get_game_config_16_byte_value(1, 0, &mut guid));
    assert_eq!(guid.0, [0; 2]);
    assert!(commands::find_random_world_sample_at_coord(
      Vector3::new(1.0, 2.0, 3.0),
      &mut sample
    ));
    assert!(!commands::find_random_world_sample_at_coord(
      Vector3::default(),
      &mut sample
    ));
  }
  assert_eq!(sample.position(), Vector3::new(17.0, -9.0, 22.0));
  assert_eq!(sample.angle_degrees(), 135.0);

  let engine = Engine::new(Duration::from_millis(200)).expect("the engine starts");
  let id = engine
    .eval(
      "const [recordFound, record] = natives.tryGetKeyedRecordData34(1);
       const [lookupFinished, emptyRecord] = natives.tryGetKeyedRecordData34(2);
       const [messageFound, message] = natives.eventsUiPeekMessage(42);
       const [pending, emptyMessage] = natives.eventsUiPeekMessage(0);
       const [copied, state] = natives.copySharedState24Bytes();
       const [configFound, guid] = natives.tryGetGameConfig16ByteValue(1, 2);
       const [configMissing, emptyGuid] = natives.tryGetGameConfig16ByteValue(1, 0);
       const [sampleFound, sample] = natives.findRandomWorldSampleAtCoord({x:1,y:2,z:3});
       const [sampleMissing, emptySample] = natives.findRandomWorldSampleAtCoord({x:0,y:0,z:0});
       return recordFound && record.position.x === 1.25 && record.position.y === -2.5 &&
         record.position.z === 3.75 && record.typeHash === 0x92345678 &&
         lookupFinished && emptyRecord.position.x === 0 && emptyRecord.typeHash === 0 &&
         messageFound && message.eventHash === 0x984750E7 && message.detail === -17 &&
         !pending && emptyMessage.eventHash === 0 &&
         copied && state.dword0 === -7 && state.dword4 === 120 && state.dword8 === 72 &&
         configFound && guid === '112233445566778899AABBCCDDEEFF00' && !configMissing && emptyGuid === null &&
         sampleFound && sample.position.x === 17 && sample.position.y === -9 && sample.position.z === 22 &&
         sample.angleDegrees === 135 && !sampleMissing && emptySample.angleDegrees === 0;",
      None,
      Instant::now(),
    )
    .expect("the code compiles");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
}
