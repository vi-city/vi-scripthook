use std::cell::RefCell;

use crate::NetworkEntryGroupDetails as Layout;

const ITEM_TAGS: [u32; Layout::MAX_ITEMS] = [0x0D9D_E9B8, 0x71D3_5CCA, 0x1783_522E];

#[derive(Default)]
pub struct NetworkGroupText {
  pub primary: [Option<String>; Layout::TEXT_COUNT],
  pub items: [Option<String>; Layout::MAX_ITEMS],
}

struct Capture {
  output: u64,
  in_items: bool,
  text: NetworkGroupText,
}

impl Capture {
  fn slot(&mut self, destination: u64, tag: u32) -> Option<&mut Option<String>> {
    if self.in_items {
      let index = ITEM_TAGS.iter().position(|&item_tag| item_tag == tag)?;
      return self.text.items.get_mut(index);
    }
    let delta = destination.checked_sub(self.output.checked_add(Layout::FIRST_TEXT_OFFSET)?)?;
    let width = size_of::<u64>() as u64;
    if !delta.is_multiple_of(width) {
      return None;
    }
    self.text.primary.get_mut(usize::try_from(delta / width).ok()?)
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

/// Captures localized text while the native writes the specified output.
pub fn with_network_group_text<T>(output: u64, call: impl FnOnce() -> T) -> (T, NetworkGroupText) {
  let _restore = Restore(CAPTURE.replace(Some(Capture {
    output,
    in_items: false,
    text: NetworkGroupText::default(),
  })));
  let result = call();
  let capture = CAPTURE
    .take()
    .expect("the call's capture is active until this guard restores the outer one");
  (result, capture.text)
}

/// The array builder sends localized text to temporary stack slots. Its output identifies the active record.
pub fn with_network_group_items<T>(destination: u64, call: impl FnOnce() -> T) -> T {
  struct Items(u64);

  impl Drop for Items {
    fn drop(&mut self) {
      CAPTURE.with_borrow_mut(|current| {
        if let Some(capture) = current.as_mut().filter(|capture| capture.output == self.0) {
          capture.in_items = false;
        }
      });
    }
  }

  let started = CAPTURE.with_borrow_mut(|current| {
    let capture = current
      .as_mut()
      .filter(|capture| !capture.in_items && capture.output.checked_add(Layout::ITEMS_OFFSET) == Some(destination))?;
    capture.in_items = true;
    Some(Items(capture.output))
  });
  let _scope = started;
  call()
}

/// Supplies one string while the writer's source is live.
pub fn capture_network_group_text(destination: u64, tag: u32, read: impl FnOnce() -> String) {
  let requested = CAPTURE.with_borrow_mut(|current| {
    current
      .as_mut()
      .and_then(|capture| capture.slot(destination, tag))
      .is_some_and(|slot| slot.is_none())
  });
  if requested {
    let text = read();
    CAPTURE.with_borrow_mut(|current| {
      if let Some(slot) = current.as_mut().and_then(|capture| capture.slot(destination, tag)) {
        slot.get_or_insert(text);
      }
    });
  }
}
