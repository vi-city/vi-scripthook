use std::sync::{Arc, atomic::Ordering};

use vi_scripthook::{
  managed::{Held, Source},
  sources,
};

mod support;
use support::vm::{Call, HANDLE_SLOTS, NEW, SLOTS, STATE, TYPES, calls, given_back, vm};

#[test]
fn an_object_is_held_by_a_handle_until_it_is_let_go_under_the_heaps_lock() {
  let _alone = vm();

  let held = Held::new(0x1234_5670).expect("a handle is free");
  assert_eq!(calls(), [Call::Take { object: 0x1234_5670 }]);
  assert_eq!(held.at(), Some(0x1234_5670));

  // The collector moved it: the handle's slot says where to.
  HANDLE_SLOTS[0].store(0x7654_3210 | 1 << 56, Ordering::Relaxed);
  assert_eq!(held.at(), Some(0x7654_3210));

  let second = Held::new(0x2222_0000).expect("another handle is free");
  assert_eq!(second.at(), Some(0x2222_0000));
  calls();

  // While the collector is at work a handle is given back later: the heap's state says so, and the game is told.
  STATE[0x80 / 8].store(1 << 8, Ordering::Relaxed);
  drop(second);
  assert_eq!(calls(), given_back(1, 1));
  STATE[0x80 / 8].store(0, Ordering::Relaxed);
  drop(held);
  assert_eq!(calls(), given_back(0, 0));
}

#[test]
fn nothing_is_held_where_the_heap_has_no_handle_left() {
  let _alone = vm();
  let held: Vec<Held> = (1..=SLOTS)
    .map(|object| Held::new(object << 12).expect("a handle is free"))
    .collect();

  assert!(Held::new(0x9000).is_none());
  drop(held);
  assert!(Held::new(0x9000).is_some());
}

#[test]
fn a_source_is_made_held_cancelled_and_disposed_of() {
  let _alone = vm();
  NEW.store(0x5555_0000, Ordering::Relaxed);

  let source = Source::new().expect("a source is made");
  assert_eq!(
    calls(),
    [
      // Of the VM's own type 60, 136 bytes a type.
      Call::NewObject {
        of: &raw const TYPES as usize + 60 * 136
      },
      Call::Take { object: 0x5555_0000 },
      Call::Construct(0x5555_0000),
    ]
  );
  // A token is its source.
  assert_eq!(source.token(), Some(0x5555_0000));

  source.cancel();
  assert_eq!(calls(), [Call::Cancel(0x5555_0000)]);

  drop(source);
  let mut expected = vec![Call::Dispose(0x5555_0000)];
  expected.extend(given_back(0, 0));
  assert_eq!(calls(), expected);
}

#[test]
fn no_source_is_made_where_the_vm_gives_no_object() {
  let _alone = vm();
  NEW.store(0, Ordering::Relaxed);

  assert!(Source::new().is_none());
  assert_eq!(calls().len(), 1, "asked for, and nothing more");
}

#[test]
fn a_source_made_for_a_wrapper_is_found_by_its_token_while_something_keeps_it() {
  let _alone = vm();
  NEW.store(0x6666_0000, Ordering::Relaxed);

  let made = sources::make().expect("a source is made");
  assert_eq!(vi_natives::Source::token(&*made), 0x6666_0000);
  let found = sources::of(0x6666_0000).expect("the source of that token");
  assert!(Arc::ptr_eq(&found, &made));
  assert!(sources::of(0x1234_0000).is_none());

  vi_natives::Source::cancel(&*made);
  assert!(calls().contains(&Call::Cancel(0x6666_0000)));

  // Let go of by all, it is disposed of and found no more.
  drop((made, found));
  assert!(calls().contains(&Call::Dispose(0x6666_0000)));
  assert!(sources::of(0x6666_0000).is_none());
}
