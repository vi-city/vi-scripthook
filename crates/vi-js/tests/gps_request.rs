//! `unsafe`: the stand-in inspects the address of the reference slot passed to the native.

#![allow(unsafe_code)]

use std::{
  cell::Cell,
  time::{Duration, Instant},
};

use vi_js::{Engine, declare};
use vi_natives::{APPLY_SCRIPT_CONTEXT_SLOT_PARAMETERS, GpsDestination, GpsRequest, GpsRequestError, Vector3};

const OBJECT: u64 = 0x1234_5678;

thread_local! {
  static SLOT: Cell<u64> = const { Cell::new(0) };
  static CALLS: Cell<usize> = const { Cell::new(0) };
}

fn host(request: &GpsRequest, call: &mut dyn FnMut(u64)) -> Result<(), GpsRequestError> {
  assert_eq!(request.slot, 2);
  match &request.destination {
    GpsDestination::Points { points, route_option } => {
      assert_eq!(points, &[Vector3::new(1.0, 2.0, 3.0), Vector3::new(4.0, 5.0, 6.0)]);
      assert!(*route_option);
      assert_eq!(request.style, Some(7));
      assert_eq!(request.flags.as_ref().expect("flags passed").flags(), 9);
    }
    GpsDestination::Blip { blip: 19 } => return Err(GpsRequestError::Unavailable),
    GpsDestination::Blip { blip } => assert_eq!(*blip, 17),
    GpsDestination::Position { position, entity } => {
      assert_eq!(*position, Vector3::new(1.0, 2.0, 3.0));
      assert!(entity.is_none());
    }
    GpsDestination::WaypointRecording { recording_key: 30, .. } => {
      return Err(GpsRequestError::RecordingUnavailable(30));
    }
    GpsDestination::WaypointRecording {
      recording_key,
      route_option,
    } => {
      assert_eq!(*recording_key, 29);
      assert!(*route_option);
    }
    GpsDestination::AssistedWaypointRecording {
      recording_key,
      route_option,
    } => {
      assert_eq!(*recording_key, 31);
      assert!(!*route_option);
    }
  }
  let root = OBJECT;
  SLOT.set(&raw const root as u64);
  call(SLOT.get());
  SLOT.set(0);
  Ok(())
}

unsafe fn invoke(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  assert_eq!(hash, APPLY_SCRIPT_CONTEXT_SLOT_PARAMETERS);
  assert!(ret.is_empty());
  assert_eq!(args, &[SLOT.get()]);
  assert_ne!(args[0], 0);
  // SAFETY: the host sets SLOT to the address of its live reference slot for this call.
  assert_eq!(unsafe { (args[0] as *const u64).read() }, OBJECT);
  CALLS.set(CALLS.get() + 1);
}

#[test]
fn gps_uses_a_root_slot_and_validates_before_invocation() {
  vi_natives::set_invoker(invoke).expect("stand-in invoker");
  // SAFETY: the registered host keeps its stack reference slot live throughout the invocation.
  unsafe { vi_natives::set_gps_request_host(host) }.expect("stand-in host");
  let native = vi_natives::NATIVES
    .iter()
    .find(|native| native.hash == APPLY_SCRIPT_CONTEXT_SLOT_PARAMETERS)
    .unwrap();
  assert_eq!(
    declare::signature(native).as_deref(),
    Some("(request: GpsRequest): void")
  );
  let declarations = declare::types([native]);
  assert!(declarations.contains("type GpsDestination"));
  assert!(declarations.contains("type Entity ="));
  let engine = Engine::new(Duration::from_millis(200)).expect("engine");
  let result = engine
    .eval(
      "const call = natives.applyScriptContextSlotParameters;
     const position = { x: 1, y: 2, z: 3 };
     const points = { kind: 'points', points: [position, { x: 4, y: 5, z: 6 }], routeOption: true };
     const group = { flags64: 0n, flags32: 0 };
     const flags = { flags: 9, groups: [group, group, group], extraFlags: 0 };
     if (call({slot: 2, destination: points, style: 7, flags}) !== undefined) return false;
     call({ slot: 2, destination: { kind: 'position', position } });
     call({ slot: 2, destination: { kind: 'blip', blip: 17 } });
     call({ slot: 2, destination: { kind: 'waypointRecording', recordingKey: 29 } });
     call({ slot: 2, destination: { kind: 'assistedWaypointRecording', recordingKey: 31, routeOption: false } });
     try { call({ slot: 2, destination: { kind: 'waypointRecording', recordingKey: 30 } }); return false; }
     catch (error) {
       if (error instanceof TypeError || !error.message.includes('GPS recording')) return false;
     }
     for (const request of [undefined, { slot: 4, destination: points },
         { slot: 2, destination: { ...points, points: [] } },
         { slot: 2, destination: { ...points, points: [{ ...position, x: 1e50 }] } },
         { slot: 2, destination: { kind: 'blip', blip: -1 } },
         { slot: 2, destination: { kind: 'blip', blip: 0.5 } },
         { slot: 2, destination: { kind: 'waypointRecording', recordingKey: 0 } }]) {
       try { call(request); return false; } catch (error) {
         if (!(error instanceof TypeError)) return false;
       }
     }
     try { call({ slot: 2, destination: { kind: 'blip', blip: 19 } }); }
     catch (error) { return error.message.includes('unavailable'); }
     return false;",
      None,
      Instant::now(),
    )
    .expect("script run");
  assert_eq!(engine.eval_result(result), Some(Ok("true".to_owned())));
  let request = GpsRequest {
    slot: 2,
    destination: GpsDestination::Blip { blip: 17 },
    style: None,
    options: None,
    flags: None,
  };
  vi_natives::with_gps_request(&request, |reference| {
    // SAFETY: the stand-in owns the reference slot supplied by its registered host.
    unsafe { vi_natives::commands::apply_script_context_slot_parameters(&reference) };
  })
  .expect("stand-in could allocate");
  assert_eq!(CALLS.get(), 6);
  assert_eq!(SLOT.get(), 0);
}
