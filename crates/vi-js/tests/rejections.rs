use std::{
  io,
  sync::Arc,
  time::{Duration, Instant},
};

use vi_js::Engine;

#[derive(Clone, Default)]
struct Lines(Arc<parking_lot::Mutex<Vec<u8>>>);

impl io::Write for Lines {
  fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
    self.0.lock().extend_from_slice(bytes);
    Ok(bytes.len())
  }

  fn flush(&mut self) -> io::Result<()> {
    Ok(())
  }
}

/// What the log has after the script `source` has run and had `ticks` more turns, 20 ms apart.
fn logged(source: &str, ticks: u32) -> String {
  let lines = Lines::default();
  let written = lines.clone();
  let subscriber = tracing_subscriber::fmt()
    .with_writer(move || written.clone())
    .with_ansi(false)
    .finish();
  tracing::subscriber::with_default(subscriber, || {
    let engine = Engine::new(Duration::from_millis(200)).expect("the engine starts");
    let now = Instant::now();
    engine.run("probe.js", source, now).expect("loads");
    for tick in 1..=ticks {
      engine.tick(now + Duration::from_millis(20) * tick);
    }
  });
  String::from_utf8(lines.0.lock().clone()).expect("text")
}

fn times(text: &str, what: &str) -> usize {
  text.matches(what).count()
}

#[test]
fn a_rejection_that_is_taken_in_the_same_turn_is_no_error() {
  let text = logged(
    "async function fails(what) { throw new Error(what); }
     try { await fails('awaited-one'); } catch {}
     fails('caught-one').catch(() => {});
     Promise.reject(new Error('chained-one')).then(() => {}).catch(() => {});
     const controller = new AbortController();
     controller.abort(new Error('aborted-one'));
     const follows = async (signal) => { signal.throwIfAborted(); };
     try { await follows(controller.signal); } catch {}
     console.log('done');",
    1,
  );
  assert!(text.contains("done"), "{text}");
  for taken in ["awaited-one", "caught-one", "chained-one", "aborted-one"] {
    assert_eq!(times(&text, taken), 0, "{taken} was taken: {text}");
  }
}

#[test]
fn a_rejection_nothing_takes_is_an_error_of_the_script_once() {
  let text = logged(
    "Promise.reject(new Error('lost-one'));
     (async () => { throw new Error('lost-two'); })();
     setTimeout(() => { throw new Error('late-one'); }, 0);",
    3,
  );
  for lost in ["lost-one", "lost-two", "late-one"] {
    assert_eq!(times(&text, lost), 1, "{lost}: {text}");
    let line = text.lines().find(|line| line.contains(lost)).expect("counted");
    assert!(line.contains("ERROR"), "{line}");
  }
  // The script's name ends an error's last line, after the stack; the line that says it loaded has it too.
  assert_eq!(times(&text, ") script=probe.js"), 3, "{text}");
}

#[test]
fn a_rejection_that_is_taken_only_in_a_later_turn_was_an_error_by_then() {
  let text = logged(
    "const slow = Promise.reject(new Error('slow-one'));
     await wait(0);
     slow.catch(() => console.log('taken'));",
    2,
  );
  assert_eq!(times(&text, "slow-one"), 1, "{text}");
  assert!(text.contains("taken"), "{text}");
}
