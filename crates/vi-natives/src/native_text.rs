use std::cell::RefCell;

use crate::NetworkRecordDetails;

const MAX_TEXTS: usize = NetworkRecordDetails::TEXT_COUNT;

struct Capture {
  first: u64,
  count: usize,
  texts: [Option<String>; MAX_TEXTS],
}

impl Capture {
  fn slot(&mut self, destination: u64) -> Option<&mut Option<String>> {
    let delta = destination.checked_sub(self.first)?;
    let cell = size_of::<u64>() as u64;
    if delta % cell != 0 || delta / cell >= self.count as u64 {
      return None;
    }
    self.texts.get_mut((delta / cell) as usize)
  }
}

thread_local! {
  static CAPTURE: RefCell<Option<Capture>> = const { RefCell::new(None) };
}

struct Restore(Option<Capture>);

impl Drop for Restore {
  fn drop(&mut self) {
    CAPTURE.replace(self.0.take());
  }
}

/// Captures the live source text for the display-name slot of this native output during `call`.
pub fn with_gamer_name_capture<T>(destination: u64, call: impl FnOnce() -> T) -> (T, Option<String>) {
  let (result, [name]) = with_native_text_capture(destination, call);
  (result, name)
}

/// Captures the live source text passed to consecutive output cells beginning at `first`.
pub fn with_native_text_capture<T, const N: usize>(first: u64, call: impl FnOnce() -> T) -> (T, [Option<String>; N]) {
  const { assert!(N > 0 && N <= MAX_TEXTS) };
  let _restore = Restore(CAPTURE.replace(Some(Capture {
    first,
    count: N,
    texts: [const { None }; MAX_TEXTS],
  })));
  let result = call();
  let mut capture = CAPTURE.take();
  let texts = std::array::from_fn(|index| capture.as_mut().and_then(|capture| capture.texts[index].take()));
  (result, texts)
}

/// The host provides the text while the source is live. Only the active call's slot is accepted.
pub fn capture_gamer_name(destination: u64, read: impl FnOnce() -> String) {
  capture_native_text(destination, read);
}

/// Supplies a source string while it is live. Only a requested output slot calls `read`.
pub fn capture_native_text(destination: u64, read: impl FnOnce() -> String) {
  let wants_text = CAPTURE.with_borrow_mut(|current| {
    current
      .as_mut()
      .and_then(|capture| capture.slot(destination))
      .is_some_and(|slot| slot.is_none())
  });
  if wants_text {
    let text = read();
    CAPTURE.with_borrow_mut(|current| {
      if let Some(slot) = current.as_mut().and_then(|capture| capture.slot(destination)) {
        slot.get_or_insert(text);
      }
    });
  }
}
