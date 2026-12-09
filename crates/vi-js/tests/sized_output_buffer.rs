// The stand-in reads the VM string and writes into the caller-owned output buffer.
#![allow(unsafe_code)]

use std::{
  cell::Cell,
  ffi::CStr,
  time::{Duration, Instant},
};

use vi_js::Engine;
use vi_natives::commands;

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

#[test]
fn sized_output_buffer_validates_length_and_returns_the_original_bytes() {
  vi_natives::set_invoker(string_copy).expect("the mock is installed");
  let mut output = [0xFF; 4];
  // SAFETY: this process uses the mock handler above.
  unsafe {
    assert!(commands::copy_vm_string_to_buffer(c"test", &mut output, 5).is_err());
    assert!(commands::copy_vm_string_to_buffer(c"test", &mut output, 0).is_err());
    commands::copy_vm_string_to_buffer(c"test", &mut output, 3).expect("the slice holds three bytes");
  }
  assert_eq!(output, [b't', b'e', 0, 0xFF]);
  assert_eq!(CALLS.get(), 1);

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
       return short instanceof Bytes && short.length === 2 && short[0] === 0xC3 && short[1] === 0 &&
         padded.join(',') === '120,121,0,0,0' && empty.length === 1 && empty[0] === 0;",
      None,
      Instant::now(),
    )
    .expect("the code compiles");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));

  let error = engine
    .eval("natives.copyVmStringToBuffer('x', 134217728)", None, Instant::now())
    .expect_err("QuickJS stops the run when the buffer exceeds its memory limit");
  assert!(error.to_string().contains("out of memory"));
  assert_eq!(CALLS.get(), 4);
}
