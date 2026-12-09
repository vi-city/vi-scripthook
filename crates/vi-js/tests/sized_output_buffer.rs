// The stand-in reads native arguments and writes into the caller-owned output buffer.
#![allow(unsafe_code)]

use std::{
  cell::Cell,
  ffi::CStr,
  time::{Duration, Instant},
};

use vi_js::Engine;
use vi_natives::{commands, types::StatId};

thread_local! {
  static CALLS: Cell<usize> = const { Cell::new(0) };
}

unsafe fn string_copy(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  assert_eq!(hash, 0x05F3_3D59_1702_14EA);
  assert_eq!(args.len(), 3);
  assert!(ret.is_empty());
  let capacity = i32::try_from(args[2]).expect("the buffer length is an int32");
  assert!(capacity > 0);
  CALLS.set(CALLS.get() + 1);
  // SAFETY: the wrappers keep the VM string live and supply capacity writable bytes.
  unsafe {
    let text = args[0] as *const u8;
    assert_ne!(*text.add(0x14) & 4, 0, "the VM string refers to external bytes");
    let chars = *text.add(0x28).cast::<*const std::ffi::c_char>();
    let source = CStr::from_ptr(chars).to_bytes();
    let written = source.len().min(capacity as usize - 1);
    let destination = args[1] as *mut u8;
    std::ptr::copy_nonoverlapping(source.as_ptr(), destination, written);
    destination.add(written).write(0);
  }
}

unsafe fn copy_output(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  if hash != 0x870F_945D_F689_3C47 {
    // SAFETY: the string command receives its regular three cells.
    unsafe { string_copy(hash, args, ret) };
    return;
  }
  assert_eq!(args.len(), 3);
  // SAFETY: the wrapper and bridge pass the address of a 12-byte StatId.
  let stat = unsafe { *(args[0] as *const [u32; 3]) };
  assert_eq!(stat, [1, 2, 3]);
  let capacity = u32::try_from(args[2]).expect("the stat capacity is a uint32");
  CALLS.set(CALLS.get() + 1);
  let source: &[u8] = match capacity {
    1 => &[0xA5],
    4 => &[0x78, 0x56, 0x34, 0x12],
    _ => {
      ret[0] = 0;
      return;
    }
  };
  // SAFETY: source has exactly the capacity of the caller's writable span.
  unsafe { std::ptr::copy_nonoverlapping(source.as_ptr(), args[1] as *mut u8, source.len()) };
  ret[0] = 1;
}

#[test]
fn sized_output_buffer_validates_length_and_returns_the_original_bytes() {
  vi_natives::set_invoker(copy_output).expect("the mock is installed");
  let mut output = [0xFF; 4];
  let stat_id = StatId([0x0000_0002_0000_0001, 3]);
  // SAFETY: this process uses the mock handler above.
  unsafe {
    assert!(commands::copy_vm_string_to_buffer(c"test", &mut output, 5).is_err());
    assert!(commands::copy_vm_string_to_buffer(c"test", &mut output, 0).is_err());
    commands::copy_vm_string_to_buffer(c"test", &mut output, 3).expect("the slice holds three bytes");
  }
  assert_eq!(output, [b't', b'e', 0, 0xFF]);
  // SAFETY: this process uses the mock handler above.
  unsafe {
    let error = commands::stat_id_get_value_bytes(&stat_id, &mut output, u32::MAX)
      .expect_err("the buffer cannot hold the requested unsigned length");
    assert_eq!(error.requested, i64::from(u32::MAX));
    assert!(commands::stat_id_get_value_bytes(&stat_id, &mut output, 4).expect("the slice holds four bytes"));
  }
  assert_eq!(output, [0x78, 0x56, 0x34, 0x12]);
  assert_eq!(CALLS.get(), 2);

  let engine = Engine::new(Duration::from_millis(300)).expect("the engine starts");
  let id = engine
    .eval(
      "const Bytes = Uint8Array;
       globalThis.Uint8Array = function () { throw Error('unexpected constructor'); };
       for (const capacity of [0, -1, 1.5, '8', 2147483648]) {
         let rejected = false;
         try { natives.copyVmStringToBuffer('x', capacity); } catch { rejected = true; }
         if (!rejected) return false;
       }
       const short = natives.copyVmStringToBuffer('é', 2);
       const padded = natives.copyVmStringToBuffer('xy', 5);
       const empty = natives.copyVmStringToBuffer('ignored', 1);
       const statId = '00000002000000010000000000000003';
       for (const capacity of [-1, 0, 1.5, '4', 4294967296]) {
         let rejected = false;
         try { natives.statIdGetValueBytes(statId, capacity); }
         catch (error) { rejected = error instanceof RangeError; }
         if (!rejected) return false;
       }
       const [readByte, one] = natives.statIdGetValueBytes(statId, 1);
       const [readDword, four] = natives.statIdGetDate(statId, 4);
       const [readMissing, missing] = natives.statIdGetValueBytes(statId, 2);
       return short instanceof Bytes && short.length === 2 && short[0] === 0xC3 && short[1] === 0 &&
         padded.join(',') === '120,121,0,0,0' && empty.length === 1 && empty[0] === 0 &&
         readByte && one.join(',') === '165' && readDword && four.join(',') === '120,86,52,18' &&
         !readMissing && missing.join(',') === '0,0';",
      None,
      Instant::now(),
    )
    .expect("the code compiles");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));

  let error = engine
    .eval("natives.copyVmStringToBuffer('x', 134217728)", None, Instant::now())
    .expect_err("QuickJS stops the run when the buffer exceeds its memory limit");
  assert!(error.to_string().contains("out of memory"));
  assert_eq!(CALLS.get(), 8);
}
