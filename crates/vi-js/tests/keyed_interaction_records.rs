// The stand-in reads the aligned lookup and updates the cached ID in the live interaction buffer.
#![allow(unsafe_code)]

use std::{
  cell::Cell,
  time::{Duration, Instant},
};

use vi_js::Engine;
use vi_natives::{ItemInteractionStartParameters, Vector3, commands, types::Ped};

const PED: [u64; 2] = [0x1234_5678_9ABC_DEF0, 0x8000_0000_0000_0001];
const CACHE: u32 = 0x89AB_CDEF;

thread_local! {
  static CALLS: Cell<usize> = const { Cell::new(0) };
}

/// # Safety
/// The generated wrapper or bridge supplies the record described by each tested native signature.
unsafe fn inspect(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  CALLS.set(CALLS.get() + 1);
  assert_eq!(ret.len(), 1);
  match hash {
    0x3F78_690E_9BF0_5522 => {
      assert_eq!(args.len(), 2);
      assert_eq!(args[0] % 16, 0);
      assert_eq!(args[1], 0xA581_DCEC);
      // SAFETY: the typed descriptor supplies four initialized, aligned cells.
      let [key, padding, xy, zw] = unsafe { *(args[0] as *const [u64; 4]) };
      assert_eq!([key, padding], [0xF123_4400, 0]);
      assert_eq!([xy, zw], Vector3::new(3.0, 5.5, -11.0).to_cells());
      ret[0] = 1;
    }
    0x09D9_3418_D2E6_43B2 => {
      assert_eq!(args.len(), 3);
      assert_eq!(&args[..2], &PED);
      let base = args[2] as *mut u8;
      // SAFETY: the interaction record supplies 67 initialized bytes, including the writable cache DWORD.
      unsafe {
        assert_eq!(base.cast::<u32>().read(), 0xBEEF_1234);
        assert_eq!(base.add(12).cast::<u32>().read(), 0x1020_3040);
        assert_eq!(base.add(52).cast::<u32>().read(), u32::MAX);
        assert_eq!(*base.add(62).cast::<[u8; 5]>(), [1, 2, 3, 254, 255]);
        let cache = base.add(4).cast::<u32>();
        if *cache == 0 {
          *cache = CACHE;
          ret[0] = 0;
        } else {
          assert_eq!(*cache, CACHE);
          ret[0] = 1;
        }
      }
    }
    _ => panic!("unexpected native {hash:016X}"),
  }
}

#[test]
fn keyed_interaction_records_preserve_cache_updates_after_false_results() {
  vi_natives::set_invoker(inspect).expect("the mock is installed");
  let mut record = ItemInteractionStartParameters::new(0xBEEF_1234, 0, 0x1020_3040, u32::MAX, [1, 2, 3, 254, 255]);
  // SAFETY: this process calls the mock handler, which updates only the cache DWORD.
  assert!(!unsafe { commands::can_start_item_interaction(Ped(PED), &mut record) });
  assert_eq!(record.cached_interaction_id(), CACHE);

  let engine = Engine::new(Duration::from_millis(300)).expect("the engine starts");
  let id = engine
    .eval(
      "const ped = '123456789ABCDEF08000000000000001';
       const record = {interactionKey:0xBEEF1234, cachedInteractionId:0, dword12:0x10203040,
         dword52:-1, options:[1,2,3,254,255]};
       for (const bad of [
         () => natives.canStartItemInteraction(ped),
         () => natives.canStartItemInteraction(ped, {...record, options:[1,2,3,254,256]}),
         () => natives.tryTrackKeyedLookupRecord({key:0xF1234400}, 0xA581DCEC)
       ]) {
         let rejected = false;
         try { bad(); } catch (error) { rejected = error instanceof TypeError; }
         if (!rejected) return false;
       }
       const [first, updated] = natives.canStartItemInteraction(ped, record);
       const [second, reused] = natives.canStartItemInteraction(ped, updated);
       return !first && second && record.cachedInteractionId === 0 && updated.cachedInteractionId === 0x89ABCDEF &&
         reused.cachedInteractionId === updated.cachedInteractionId && reused.options.join(',') === '1,2,3,254,255' &&
         natives.tryTrackKeyedLookupRecord({key:0xF1234400, position:{x:3,y:5.5,z:-11}}, 0xA581DCEC);",
      None,
      Instant::now(),
    )
    .expect("the code runs");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
  assert_eq!(CALLS.get(), 4);
}
