use vi_process::tls;

thread_local! {
  static OF_THIS_THREAD: u32 = const { 7 };
}

#[test]
fn a_thread_has_a_block_for_the_modules_that_keep_storage_and_none_past_them() {
  // Touched, so this thread has its storage.
  assert_eq!(OF_THIS_THREAD.with(|value| *value), 7);
  let here = tls::block(0).expect("the test's own module keeps thread-local storage");
  assert_ne!(here, 0);
  assert_eq!(tls::block(0), Some(here));
  let elsewhere = std::thread::spawn(|| tls::block(0)).join().expect("the thread ends");
  assert_ne!(elsewhere, Some(here));

  assert_eq!(tls::block(usize::MAX / 8), None);
  assert_eq!(tls::block(usize::MAX), None);
}
