use vi_scripthook::pool::Pool;

mod support;
use support::library_and_script;

/// A thread of the game with its context: of the pool where it has what loads assets in its name, which holds the
/// thread's number.
struct Running {
  thread: Vec<u64>,
  context: [u64; 2],
  _loader: Vec<u64>,
}

impl Running {
  fn new(program: usize, number: u64, of_the_pool: bool) -> Self {
    let loader = vec![0, 0, 0, number << 32];
    let mut thread = vec![0u64; 0x380 / 8];
    thread[0x270 / 8] = program as u64;
    thread[0x348 / 8] = number;
    if of_the_pool {
      thread[0x378 / 8] = loader.as_ptr() as u64;
    }
    let context = [0, thread.as_ptr() as u64];
    Self {
      thread,
      context,
      _loader: loader,
    }
  }

  fn caller(&self, pool: &Pool) -> Option<u32> {
    pool
      .caller(self.context.as_ptr() as usize, self.thread.as_ptr() as usize)
      .map(|script| script.thread)
  }
}

#[test]
fn a_call_is_of_the_pool_where_its_thread_has_what_loads_assets_for_it() {
  let (_library, script) = library_and_script();
  let pooled = Running::new(script.at(), 7, true);
  let other = Running::new(script.at(), 9, false);
  let pool = Pool::default();

  assert_eq!(pooled.caller(&pool), Some(7));
  assert_eq!(other.caller(&pool), None);
  // Seen again, each is what it was.
  assert_eq!(other.caller(&pool), None);
  assert_eq!(pooled.caller(&pool), Some(7));
}

#[test]
fn a_thread_seen_not_to_be_of_the_pool_is_not_read_again() {
  let (_library, script) = library_and_script();
  let mut other = Running::new(script.at(), 9, false);
  let pool = Pool::default();
  assert_eq!(other.caller(&pool), None);

  // Its memory now says it is of the pool, which a thread never becomes: it is known by its address.
  other.thread[0x378 / 8] = other._loader.as_ptr() as u64;
  assert_eq!(other.caller(&pool), None);
}

#[test]
fn a_context_that_cannot_be_read_is_no_thread_of_the_pool() {
  let pool = Pool::default();
  let nothing = [0u64; 2];
  assert!(pool.caller(nothing.as_ptr() as usize, 0).is_none());
  assert!(pool.caller(0x10, 0x10).is_none());
}
