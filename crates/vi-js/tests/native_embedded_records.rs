// The stand-in reads the temporary native records and their nested VM values.
#![allow(unsafe_code)]

use std::{
  cell::Cell,
  ffi::CStr,
  time::{Duration, Instant},
};

use vi_js::Engine;
use vi_natives::{InteractionActionSettings, VehicleManagementEventData, commands, types::InteractionActionId};

thread_local! {
  static CALLS: Cell<usize> = const { Cell::new(0) };
}

unsafe fn check_dwords(pointer: u64, expected: &[u32]) {
  if expected.is_empty() {
    assert_eq!(pointer, 0);
    return;
  }
  let words = pointer as *const u32;
  assert!(!words.is_null());
  // SAFETY: the mock receives the live array that the wrapper prepares for this record.
  let (count, data) = unsafe { (*words.add(2), std::slice::from_raw_parts(words.add(10), expected.len())) };
  assert_eq!(count as usize, expected.len());
  assert_eq!(data, expected);
}

unsafe fn inspect(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  CALLS.set(CALLS.get() + 1);
  assert!(ret.is_empty());
  match hash {
    0xF48D_DC9D_EA4A_BEAA => {
      assert_eq!(args.len(), 2);
      // SAFETY: the interaction record holds three cells, with an optional VM string in the last cell.
      unsafe {
        let [first, second, text] = *(args[1] as *const [u64; 3]);
        assert_eq!([first, second], [0xFFFF_FFFF_4000_0000, 0x0000_0007_0000_0000]);
        if args[0] == 2 {
          assert_eq!(text, 0);
        } else {
          assert_eq!(args[0], 1);
          assert_ne!(text, 0);
          let text = text as *const u8;
          assert_ne!(*text.add(0x14) & 4, 0);
          let chars = *text.add(0x28).cast::<*const std::ffi::c_char>();
          assert_eq!(CStr::from_ptr(chars), c"Launch");
        }
      }
    }
    0xB3F4_8E67_3F45_4605 => {
      assert_eq!(args.len(), 1);
      // SAFETY: the vehicle event record holds three cells and a live labels array when supplied.
      unsafe {
        let [action, name, labels] = *(args[0] as *const [u64; 3]);
        assert_eq!([action, name], [(2 << 32) | 1, 3]);
        check_dwords(labels, &[0x1122_3344, 0xFFFF_FFFF]);
      }
    }
    0xB632_FA11_4CF4_ED4F => {
      assert_eq!(args.len(), 1);
      // SAFETY: the UI event record holds four cells and live arrays for its supplied names.
      unsafe {
        let [ui, names, texts, nav] = *(args[0] as *const [u64; 4]);
        assert_eq!(ui, (5 << 32) | 4);
        assert_eq!(nav, 0xFEDC_BA98_7654_3210);
        let expected: [u32; 64] = std::array::from_fn(|index| index as u32);
        check_dwords(names, &expected);
        check_dwords(texts, &[]);
      }
    }
    _ => panic!("unexpected native hash {hash:016X}"),
  }
}

#[test]
fn native_embedded_records_keep_nested_storage_live_for_rust_and_js() {
  vi_natives::set_invoker(inspect).expect("the mock is installed");
  // SAFETY: the wrappers invoke the test's stand-in, which reads the supplied records synchronously.
  unsafe {
    commands::set_interaction_action_settings_and_text(
      InteractionActionId([1]),
      &InteractionActionSettings {
        fields: [0x4000_0000, u32::MAX, 0, 7],
        text: Some(c"Launch"),
      },
    );
    commands::submit_vehicle_management_event(&VehicleManagementEventData {
      action_type: 1,
      action_subtype: 2,
      vehicle_name: 3,
      vehicle_labels: [0x1122_3344, u32::MAX, 100],
    });
  }

  let engine = Engine::new(Duration::from_millis(300)).expect("the engine starts");
  let id = engine
    .eval(
      "const fields = [0x40000000, -1, 0, 7];
       const set = natives.setInteractionActionSettingsAndText;
       const car = natives.submitVehicleManagementEvent;
       const vehicle = {actionType: 1, actionSubtype: 2, vehicleName: 3};
       for (const bad of [
         () => set('0000000000000001', {fields, text: String.fromCharCode(0)}),
         () => set('0000000000000001', {fields: [1], text: null}),
         () => set('0000000000000001'),
         () => car({...vehicle, vehicleLabels: ['bad']})
       ]) {
         let rejected = false;
         try { bad(); } catch (error) { rejected = error instanceof TypeError; }
         if (!rejected) return false;
       }
       set('0000000000000001', {fields, text: 'Launch'});
       set('0000000000000002', {fields, text: null});
       car({...vehicle, vehicleLabels: [0x11223344, -1, 'past limit']});
       natives.submitUiStateEvent({
         uiType: 4, uiSubtype: 5,
         objectNames: Array.from({length: 65}, (_, index) => index),
         objectTextNames: [],
         navigationId: 0xFEDCBA9876543210n
       });
       return true;",
      None,
      Instant::now(),
    )
    .expect("the code runs");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
  assert_eq!(CALLS.get(), 6);
}
