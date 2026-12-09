// The mock reads and writes native records through the pointers laid out by the bridge.
#![allow(unsafe_code)]

use std::time::{Duration, Instant};

use vi_js::Engine;
use vi_natives::{
  KeyCodeInfo, ScriptContextFlagGroup, ScriptContextSlotFlags, Vector3, WorldSample, commands, types::Guid128,
};

const KEY_CODE: u32 = 0xFA11_0BAD;
const CODES: [i32; 8] = [7, -4, 0, 11, 99, i32::MIN, -1, 42];

unsafe fn record_handler(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  if hash == 0x5163_68F7_6EA0_F2D6 {
    write_context_flags(args, ret);
    return;
  }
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
    0x0D3B_02C0_A1B2_C9A8 => {
      assert_eq!(args.len(), 2);
      if args[0] == 0 {
        ret[0] = 0;
        return;
      }
      assert_eq!(args[0], 42);
      let record = args[1] as *mut u32;
      // SAFETY: the output holds 48 writable bytes, including the count at +0x2C.
      unsafe {
        record.add(2).write(KEY_CODE);
        record
          .add(3)
          .cast::<i32>()
          .copy_from_nonoverlapping(CODES.as_ptr(), CODES.len());
        record.add(11).write(CODES.len() as u32);
      }
    }
    _ => panic!("unexpected command {hash:016X}"),
  }
  ret[0] = 1;
}

fn write_context_flags(args: &[u64], ret: &[u64]) {
  assert_eq!(args.len(), 1);
  assert!(ret.is_empty());
  // SAFETY: both the generated wrapper and the bridge pass a live pointer cell aimed at the 64-byte record.
  let cells = unsafe { &mut **(args[0] as *const *mut [u64; 8]) };
  assert_eq!(*cells, [0, 1, 0x1_0000_0000, 4, 2, 8, 16, (32 << 32) | 64]);
  cells[1] |= 0x8000_0000;
  cells[2] |= 2;
  cells[3] |= 1;
  cells[4] |= 4;
  cells[5] |= 2;
  cells[6] |= 1 << 50;
  cells[7] |= (128 << 32) | 1;
}

fn check_context_flags(engine: &Engine) {
  let mut flags = ScriptContextSlotFlags::new(
    1,
    [
      ScriptContextFlagGroup {
        flags64: 0x1_0000_0000,
        flags32: 4,
      },
      ScriptContextFlagGroup { flags64: 2, flags32: 8 },
      ScriptContextFlagGroup {
        flags64: 16,
        flags32: 64,
      },
    ],
    32,
  );
  // SAFETY: the test's mock inspects and writes this record in the same call.
  unsafe { commands::apply_script_context_slot_parameters_2(&mut flags) };
  assert_eq!(flags.flags(), 0x8000_0001);
  assert_eq!(
    flags.groups().map(|group| group.flags64),
    [0x1_0000_0002, 6, (1 << 50) | 16]
  );
  assert_eq!(flags.groups().map(|group| group.flags32), [5, 10, 65]);
  assert_eq!(flags.extra_flags(), 160);

  let id = engine.eval(
    "const input = { flags: 1, extraFlags: 32, groups: [
       { flags64: 0x100000000n, flags32: 4 }, { flags64: 2n, flags32: 8 }, { flags64: 16n, flags32: 64 }
     ] };
     const actual = natives.applyScriptContextSlotParameters2(input);
     let invalid = 0;
     for (const value of [null, 42, {...input, groups: []}, {...input, groups: [{...input.groups[0], flags64: 1}, ...input.groups.slice(1)]}]) {
       try { natives.applyScriptContextSlotParameters2(value); } catch (error) { if (error instanceof TypeError) ++invalid; }
     }
     const observed = [invalid, actual.flags, actual.extraFlags, actual.groups.map(g => [String(g.flags64), g.flags32]), input.flags, input.groups[0].flags32];
     const passes = invalid === 4 && actual.flags === 0x80000001 && actual.extraFlags === 160 &&
       actual.groups[0].flags64 === 0x100000002n && actual.groups[0].flags32 === 5 &&
       actual.groups[1].flags64 === 6n && actual.groups[1].flags32 === 10 &&
       actual.groups[2].flags64 === ((1n << 50n) | 16n) && actual.groups[2].flags32 === 65 &&
       input.flags === 1 && input.groups[0].flags32 === 4;
     return passes || JSON.stringify(observed);",
    None,
    Instant::now(),
  ).expect("the code compiles");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
}

#[test]
fn fixed_output_records_decode_checked_fields_and_config_guid() {
  vi_natives::set_invoker(record_handler).expect("the mock is installed");
  let mut guid = Guid128([u64::MAX; 2]);
  let mut sample = WorldSample::default();
  let mut key_code = KeyCodeInfo::default();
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
    assert!(commands::try_copy_keyed_record_entry_array(42, &mut key_code));
  }
  assert_eq!(key_code.key(), KEY_CODE);
  assert_eq!(key_code.codes().collect::<Vec<_>>(), CODES);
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
       const [keyFound, keyCode] = natives.tryCopyKeyedRecordEntryArray(42);
       const [keyMissing, emptyKey] = natives.tryCopyKeyedRecordEntryArray(0);
       return recordFound && record.position.x === 1.25 && record.position.y === -2.5 &&
         record.position.z === 3.75 && record.typeHash === 0x92345678 &&
         lookupFinished && emptyRecord.position.x === 0 && emptyRecord.typeHash === 0 &&
         messageFound && message.eventHash === 0x984750E7 && message.detail === -17 &&
         !pending && emptyMessage.eventHash === 0 &&
         copied && state.dword0 === -7 && state.dword4 === 120 && state.dword8 === 72 &&
         configFound && guid === '112233445566778899AABBCCDDEEFF00' && !configMissing && emptyGuid === null &&
         sampleFound && sample.position.x === 17 && sample.position.y === -9 && sample.position.z === 22 &&
         sample.angleDegrees === 135 && !sampleMissing && emptySample.angleDegrees === 0 &&
         keyFound && keyCode.key === 0xFA110BAD && keyCode.codes.join(',') === '7,-4,0,11,99,-2147483648,-1,42' &&
         !keyMissing && emptyKey.key === 0 && emptyKey.codes.length === 0;",
      None,
      Instant::now(),
    )
    .expect("the code compiles");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
  check_context_flags(&engine);
}
