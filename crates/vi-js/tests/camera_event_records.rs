// The mock reads each checked layout through the same pointer as the game handler.
#![allow(unsafe_code)]

use std::{
  cell::Cell,
  time::{Duration, Instant},
};

use vi_js::Engine;
use vi_natives::{CameraStateRecord, EventStartData, SkyCameraSwitchParameters, Vector3, commands};

thread_local! {
  static CALLS: Cell<u32> = const { Cell::new(0) };
}

const CAMERA: CameraStateRecord = CameraStateRecord([1.25, -2.5, 3.75, 4.0, -5.0, 6.0, 7.0, 8.0]);
const SKY: SkyCameraSwitchParameters = SkyCameraSwitchParameters {
  origin: Vector3::new(1.0, 2.0, 3.0),
  destination: Vector3::new(4.0, 5.0, 6.0),
  source_model_key: 0xAABB_CCDD_EEFF_0102,
  destination_model_key: 42,
  float30: -3.25,
  byte34: 1,
  byte35: 2,
  options: 0x1234_5678,
  switch_type: 4,
};
const EVENT: EventStartData = EventStartData {
  trigger_type: 1,
  content_id: [0x5566_7788, 0x1122_3344, 0xDDEE_FF00, 0x99AA_BBCC],
  event_variant: 2,
  event_type: 3,
  event_subtype: 4,
  playthrough_id: [0xAABB_CCDD, 0x1122_3344],
  mission_giver: 5,
  launch_method: 6,
  vehicle_name: 7,
};

unsafe fn submit(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  assert!(ret.is_empty());
  let address = args[0];
  match hash {
    0xE7F3_E8D7_43D5_69FC => {
      assert_eq!(address % 32, 0);
      assert_eq!(args[1], 125);
      // SAFETY: the wrapper and bridge both supply an aligned camera state.
      assert_eq!(unsafe { *(address as *const CameraStateRecord) }, CAMERA);
    }
    0x4FE0_642E_29F9_4E2F => {
      assert_eq!(address % 16, 0);
      // SAFETY: the wrapper and bridge supply the switch's complete record.
      assert_eq!(unsafe { *(address as *const SkyCameraSwitchParameters) }, SKY);
    }
    0xB072_DED4_B662_2B03 => {
      // SAFETY: the wrapper and bridge supply the packed event payload.
      assert_eq!(unsafe { *(address as *const EventStartData) }, EVENT);
    }
    0x0D8A_D851_9808_6247 => assert_eq!(address % 16, 0),
    _ => panic!("unexpected command {hash:016X}"),
  }
  CALLS.set(CALLS.get() + 1);
}

#[test]
fn camera_event_records_have_the_observed_layouts() {
  assert_eq!(size_of::<CameraStateRecord>(), 32);
  assert_eq!(size_of::<SkyCameraSwitchParameters>(), 64);
  assert_eq!(size_of::<EventStartData>(), 52);
  assert_eq!(std::mem::offset_of!(SkyCameraSwitchParameters, options), 0x38);
  assert_eq!(std::mem::offset_of!(EventStartData, content_id), 4);
  assert_eq!(std::mem::offset_of!(EventStartData, playthrough_id), 32);
  vi_natives::set_invoker(submit).expect("the mock is installed");
  // SAFETY: the stand-in only reads the supplied records.
  unsafe {
    commands::set_timed_or_immediate_camera_state_record(&CAMERA, 125);
    commands::start_sky_camera_character_switch(&SKY);
    commands::submit_event_start_event(&EVENT);
  }

  let engine = Engine::new(Duration::from_millis(200)).expect("the engine starts");
  let id = engine
    .eval(
      "for (const invalid of [null, [1, 2], [1, 2, 3, 4, 5, 6, 7, 1e50]]) {
         let rejected = false;
         try { natives.setTimedOrImmediateCameraStateRecord(invalid, 125); }
         catch (error) { rejected = error instanceof TypeError; }
         if (!rejected) return false;
       }
       natives.setTimedOrImmediateCameraStateRecord([1.25, -2.5, 3.75, 4, -5, 6, 7, 8], 125);
       natives.startSkyCameraCharacterSwitch({
         origin: { x: 1, y: 2, z: 3 }, destination: { x: 4, y: 5, z: 6 },
         sourceModelKey: 0xAABBCCDDEEFF0102n, destinationModelKey: 42n,
         float30: -3.25, byte34: 1, byte35: 2, options: 0x12345678, switchType: 4
       });
       natives.submitEventStartEvent({
         triggerType: 1, contentId: '112233445566778899AABBCCDDEEFF00',
         eventVariant: 2, eventType: 3, eventSubtype: 4, playthroughId: 0x11223344AABBCCDDn,
         missionGiver: 5, launchMethod: 6, vehicleName: 7
       });
       natives.startActivityTransition('1000000000000000'.repeat(8));
       return true;",
      None,
      Instant::now(),
    )
    .expect("the code compiles");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
  assert_eq!(CALLS.get(), 7);
}
