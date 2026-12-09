use std::cell::RefCell;

struct Capture {
  destination: u64,
  name: Option<String>,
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
  let _restore = Restore(CAPTURE.replace(Some(Capture {
    destination,
    name: None,
  })));
  let result = call();
  let name = CAPTURE.take().and_then(|capture| capture.name);
  (result, name)
}

/// The host provides the text while the source is live. Only the active call's slot is accepted.
pub fn capture_gamer_name(destination: u64, read: impl FnOnce() -> String) {
  let matches = CAPTURE.with_borrow(|current| {
    current
      .as_ref()
      .is_some_and(|capture| capture.destination == destination && capture.name.is_none())
  });
  if matches {
    let name = read();
    CAPTURE.with_borrow_mut(|current| {
      if let Some(capture) = current.as_mut().filter(|capture| capture.destination == destination) {
        capture.name.get_or_insert(name);
      }
    });
  }
}
