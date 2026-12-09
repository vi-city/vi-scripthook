// The mock copies each native's fixed output record into the bridge's destination.
#![allow(unsafe_code)]

use std::time::{Duration, Instant};

use vi_js::Engine;
use vi_natives::Vector3;

unsafe fn record_handler(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  assert_eq!(args.len(), 2);
  match hash {
    0xE888_11CD_02DE_54CE => {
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
      if args[0] == 0 {
        ret[0] = 0;
        return;
      }
      assert_eq!(args[0], 42);
      let header = u64::from(0x9847_50E7_u32) | (u64::from((-17_i32) as u32) << 32);
      // SAFETY: the bridge reserves three writable cells for the queue message.
      unsafe { *(args[1] as *mut [u64; 3]) = [header, 0x11, 0x22] };
    }
    _ => panic!("unexpected command {hash:016X}"),
  }
  ret[0] = 1;
}

#[test]
fn fixed_output_records_decode_the_keyed_position_and_ui_header() {
  vi_natives::set_invoker(record_handler).expect("the mock is installed");
  let engine = Engine::new(Duration::from_millis(200)).expect("the engine starts");
  let id = engine
    .eval(
      "const [recordFound, record] = natives.tryGetKeyedRecordData34(1);
       const [lookupFinished, emptyRecord] = natives.tryGetKeyedRecordData34(2);
       const [messageFound, message] = natives.eventsUiPeekMessage(42);
       const [pending, emptyMessage] = natives.eventsUiPeekMessage(0);
       return recordFound && record.position.x === 1.25 && record.position.y === -2.5 &&
         record.position.z === 3.75 && record.typeHash === 0x92345678 &&
         lookupFinished && emptyRecord.position.x === 0 && emptyRecord.typeHash === 0 &&
         messageFound && message.eventHash === 0x984750E7 && message.detail === -17 &&
         !pending && emptyMessage.eventHash === 0;",
      None,
      Instant::now(),
    )
    .expect("the code compiles");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
}
