// The stand-in reads packed descriptors from the callers' live storage.
#![allow(unsafe_code)]

use std::{
  cell::Cell,
  time::{Duration, Instant},
};

use vi_js::Engine;
use vi_natives::{DescriptorIdentity, LinkedEntriesDescriptor, commands, types::Guid128};

thread_local! {
  static CALLS: Cell<u32> = const { Cell::new(0) };
}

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
/// The call must use one of the three tested native signatures and keep its inputs live.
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
    _ => panic!("unexpected native {hash:016X}"),
  }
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
}
