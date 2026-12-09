// The mock reads the packed record supplied by the generated wrapper or QuickJS.
#![allow(unsafe_code)]

use std::{
  cell::Cell,
  time::{Duration, Instant},
};

use vi_js::{Engine, declare};
use vi_natives::{
  NATIVES, TaggedParameterKind, TaggedParameterRecord, commands,
  types::{
    CameraActionEventData, EntityComponent33DefaultDescriptor, EntityComponent33Descriptor, LocationActionEventData,
    NetworkEntryDescriptor,
  },
};

thread_local! {
  static CALLS: Cell<u32> = const { Cell::new(0) };
}

const TAGGED_HASH: u64 = 0xE519_1875_03FA_DA24;
const WORDS: [u32; 9] = [0xCAFE_1234, u32::MAX, 3, 4, 5, 6, 7, 8, 9];
const DESCRIPTOR: [u32; 12] = [0x1D27_16A5, 0xEFFF_D54F, 0, 0, u32::MAX, u32::MAX, 0, 0, 0, 0, 0, 1];
const NETWORK: [u32; 5] = [0xE4DF_46D5, 2, 3, 4, 5];

unsafe fn check_words(pointer: u64, expected: &[u32]) {
  assert_eq!(pointer % 4, 0);
  // SAFETY: the entry points provide readable storage for exactly this command's field count.
  let words = unsafe { std::slice::from_raw_parts(pointer as *const u32, expected.len()) };
  assert_eq!(words, expected);
}

unsafe fn mock_submit(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  CALLS.set(CALLS.get() + 1);
  if hash == TAGGED_HASH {
    write_tagged_record(args, ret);
    return;
  }
  assert!(ret.is_empty());
  if matches!(hash, 0x11F7_0E93_6A5B_D8C4 | 0x6DDF_1206_165E_7BFC) {
    assert_eq!(&args[..2], &[0, 0]);
    let explicit = hash == 0x11F7_0E93_6A5B_D8C4;
    assert_eq!(&args[3..], if explicit { &[1, 0][..] } else { &[] });
    let count = if explicit { 12 } else { 11 };
    // SAFETY: the component wrappers place the aligned descriptor after the two entity cells.
    unsafe { check_words(args[2], &DESCRIPTOR[..count]) };
    return;
  }
  assert_eq!(args.len(), 1);
  let count = match hash {
    0x4D96_E0CB_D540_401B => {
      // SAFETY: the network descriptor is five DWORDs in the only argument.
      unsafe { check_words(args[0], &NETWORK) };
      return;
    }
    0xB156_FF78_7B80_57AC => 6,
    0xB69F_133E_ADFB_8D13 | 0xBA43_A917_EB3B_7F52 => 7,
    0xB915_44EC_9476_D61C => 8,
    0xBCCF_DDF4_3BD5_42E9 => 9,
    _ => panic!("unexpected command {hash:016X}"),
  };
  // SAFETY: the entry points provide readable storage for exactly this command's field count.
  unsafe { check_words(args[0], &WORDS[..count]) };
}

fn write_tagged_record(args: &[u64], ret: &mut [u64]) {
  assert_eq!(args.len(), 4);
  assert_eq!(ret.len(), 1);
  assert_eq!(&args[..2], &[0x1234, 0xBEEF]);
  assert_eq!(args[3] % 16, 8);
  let header = args[3] as *const u64;
  // SAFETY: both wrappers pass a live record header and one of the eight descriptors.
  let tag = unsafe { *((*header as *const u32).add(6)) };
  let (kind, last) = match tag {
    0xC72D_7977 => (7, 46),
    0xF493_F93D => (8, 8),
    0xB32F_90B2 => (10, 46),
    0xECEC_B1E5 => (11, 4),
    0x66D0_D6AD => (12, 19),
    0x6971_7209 => (13, 46),
    0x2AB6_B741 => (14, 13),
    0xC53E_4672 => (15, 1),
    _ => panic!("unexpected type tag {tag:08X}"),
  };
  // SAFETY: the payload begins after the header and holds every word written for the selected kind.
  let payload = unsafe { std::slice::from_raw_parts_mut(header.add(1).cast_mut().cast::<u32>(), last + 1) };
  assert!(payload.iter().all(|&word| word == 0));
  if args[2] == u64::from(u32::MAX) {
    return;
  }
  assert_eq!(args[2], 2);
  payload[0] = kind;
  payload[last] = 0xFEDC_BA98;
  ret[0] = 1;
}

fn check_tagged_parameter_records(engine: &Engine) {
  let mut record = TaggedParameterRecord::new(TaggedParameterKind::Type13);
  // SAFETY: the mock reads the descriptor and writes within the 192-byte payload.
  unsafe {
    assert!(commands::try_dispatch_tagged_parameter_request(
      0x1234,
      0xBEEF,
      2,
      &mut record
    ));
    assert_eq!(record.words().count(), 48);
    assert_eq!(record.words().nth(46), Some(0xFEDC_BA98));
    assert!(!commands::try_dispatch_tagged_parameter_request(
      0x1234,
      0xBEEF,
      u32::MAX,
      &mut record
    ));
  }
  assert!(record.words().all(|word| word == 0));
  assert!(TaggedParameterRecord::from_cells([0; 25]).is_none());
  let native = NATIVES
    .iter()
    .find(|native| native.hash == TAGGED_HASH)
    .expect("tagged requests are generated");
  assert_eq!(
    declare::signature(native).as_deref(),
    Some(
      "(registryKey: number | bigint, listKey: number | bigint, entryIndex: number, recordType: TaggedParameterKind): [boolean, TaggedParameterResult]"
    )
  );

  let id = engine.eval(
    "const call = natives.tryDispatchTaggedParameterRequest;
     for (const [kind, length, last] of [[7,48,46],[8,12,8],[10,48,46],[11,8,4],[12,20,19],[13,48,46],[14,16,13],[15,2,1]]) {
       const [ok,result] = call(0x1234,0xBEEFn,2,kind);
       if (!ok || result.kind !== kind || result.words.length !== length ||
           result.words[0] !== kind || result.words[last] !== 0xFEDCBA98) return false;
     }
     for (const invalid of [null,9,15.5,'7']) {
       let rejected = false;
       try { call(0x1234,0xBEEF,2,invalid); }
       catch (error) { rejected = error instanceof TypeError; }
       if (!rejected) return false;
     }
     const [ok,empty] = call(0x1234,0xBEEF,0xFFFFFFFF,15);
     return !ok && empty.kind === 15 && empty.words.join(',') === '0,0';",
    None,
    Instant::now(),
  ).expect("the script runs");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
}

#[test]
fn native_dword_records_pack_the_verified_fields_and_reject_invalid_values() {
  vi_natives::set_invoker(mock_submit).expect("the mock is installed");
  assert_eq!(size_of::<CameraActionEventData>(), 28);
  assert_eq!(size_of::<LocationActionEventData>(), 36);
  assert_eq!(size_of::<EntityComponent33Descriptor>(), 48);
  assert_eq!(size_of::<EntityComponent33DefaultDescriptor>(), 44);
  assert_eq!(size_of::<NetworkEntryDescriptor>(), 20);
  let record = LocationActionEventData(WORDS);
  assert_eq!(LocationActionEventData::from_cells(record.to_cells()), record);
  // SAFETY: this process uses the mock handler above.
  unsafe { commands::submit_location_action_event(&record) };

  let engine = Engine::new(Duration::from_millis(200)).expect("the engine starts");
  let id = engine
    .eval(
      "const words = [0xCAFE1234, -1, 3, 4, 5, 6, 7, 8, 9];
       for (const invalid of [
         null, words, words.slice(0, 5), [1, 2, 3, 4, 5, 1.5],
         [1, 2, 3, 4, 5, 4294967296], [1, 2, 3, 4, 5, '6'],
       ]) {
         let rejected = false;
         try { natives.submitPackedFourEntryRequest(invalid); }
         catch (error) { rejected = error instanceof TypeError; }
         if (!rejected) return false;
       }
       natives.submitPackedFourEntryRequest(words.slice(0, 6));
       natives.submitCameraActionEvent(words.slice(0, 7));
       natives.submitMicrogameOverEvent(words.slice(0, 7));
       natives.submitPlayerProgressEvent(words.slice(0, 8));
       natives.submitLocationActionEvent(words);
       const descriptor = [0x1D2716A5, 0xEFFFD54F, 0, 0, -1, -1, 0, 0, 0, 0, 0, 1];
       natives.applyEntityComponent33Descriptor(null, descriptor, 1, 0);
       natives.applyEntityComponent33DescriptorWithDefaultMode(null, descriptor.slice(0, 11));
       natives.applyNetworkEntryDescriptor([0xE4DF46D5, 2, 3, 4, 5]);
       return true;",
      None,
      Instant::now(),
    )
    .expect("the code compiles");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
  assert_eq!(CALLS.get(), 9);
  check_tagged_parameter_records(&engine);
  assert_eq!(CALLS.get(), 20);
}
