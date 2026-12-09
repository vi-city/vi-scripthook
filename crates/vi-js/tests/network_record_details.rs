//! The stand-in writes the record even when its lookup fails.

#![allow(unsafe_code)]

use std::time::{Duration, Instant};

use vi_js::{Engine, declare};
use vi_natives::{NetworkRecordDetails, capture_native_text, signature::ManagedOutput};

fn scope(output: ManagedOutput, run: &mut dyn FnMut()) {
  assert_eq!(output, ManagedOutput::NetworkRecordDetails);
  run();
}

unsafe fn invoke(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  assert_eq!(hash, 0x30B2_B1F2_CA2D_FA11);
  let [id, address] = *args else {
    panic!("wrong arguments")
  };
  // SAFETY: the bridge passes eight initialized output cells to this command.
  let output = unsafe { &mut *(address as *mut [u64; 8]) };
  assert_eq!(*output, [0; 8]);
  let slot = address + NetworkRecordDetails::FIRST_TEXT_OFFSET;
  capture_native_text(slot - 8, || panic!("the record ID is outside the capture"));
  capture_native_text(slot + 1, || panic!("the call accepted a misaligned slot"));
  capture_native_text(slot + 40, || panic!("the sale date is outside the capture"));
  for (index, text) in ["Notice", "", "Offer", "₴100", "~strike~₴200~strike~"]
    .into_iter()
    .enumerate()
  {
    if id != 2 || index != 4 {
      capture_native_text(slot + index as u64 * 8, || text.to_owned());
    }
  }
  // The VM text cells are not readable native pointers in this stand-in.
  *output = [id, 1, 1, 1, 1, 1, (-1i64) as u64, 0x01_0001];
  ret[0] = u64::from(id != 0);
}

#[test]
fn network_record_details_copies_all_text_on_found_and_miss() {
  vi_natives::set_invoker(invoke).expect("the stand-in is installed");
  // SAFETY: the stand-in keeps the storage live through the managed output callback.
  unsafe { vi_natives::set_managed_output_scope(scope) }.expect("the scope is installed");
  let native = vi_natives::NATIVES
    .iter()
    .find(|native| native.hash == 0x30B2_B1F2_CA2D_FA11)
    .unwrap();
  assert_eq!(
    declare::signature(native).as_deref(),
    Some("(recordId: number): [boolean, NetworkRecordDetails]")
  );
  let engine = Engine::new(Duration::from_millis(200)).expect("the JS engine starts");
  let id = engine
    .eval(
      "const call = natives.tryGetNetworkRecordDetails;
       const [found, details] = call(4294967295);
       const [miss, defaults] = call(0);
       let missing = false;
       try { call(2); } catch (error) { missing = error.message.includes('all five captured texts'); }
       return found && !miss && missing && details.recordId === 4294967295 &&
         details.text8 === 'Notice' && details.text16 === '' && details.text24 === 'Offer' &&
         details.formattedPrice === '₴100' && details.formattedBasePrice === '~strike~₴200~strike~' &&
         details.saleEndDate === -1n && details.inUserCollection && !details.hasProductId &&
         details.specialRecord && defaults.recordId === 0 && defaults.text24 === 'Offer';",
      None,
      Instant::now(),
    )
    .expect("the test script compiles");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
}
