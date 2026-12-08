use std::{
  sync::{Arc, Mutex},
  thread,
};

use vi_link::{Answer, Evaluation, Level, LogLine, Output, Request, Server, Status, Tick};
use vi_mcp::game::Game;

fn pipe(test: &str) -> String {
  format!(r"\\.\pipe\vi-mcp-test-{}-{test}", std::process::id())
}

/// A stand-in for the scripthook on a pipe of the test's own, answering with `answer`.
fn game(test: &str, answer: impl Fn(Request) -> Answer + Send + Sync + 'static) -> Game {
  let pipe = pipe(test);
  let server = Server::bind(&pipe).expect("the pipe is free");
  thread::spawn(move || server.run(answer));
  Game::new(pipe)
}

fn line(number: u64, text: &str) -> LogLine {
  LogLine {
    number,
    level: Level::Info,
    source: "script".to_owned(),
    text: text.to_owned(),
  }
}

/// The log a scripthook would serve from `lines`, which are numbered from one without gaps.
fn output(lines: &[LogLine], after: u64) -> Answer {
  Answer::Output(Output {
    lines: lines.iter().filter(|line| line.number > after).cloned().collect(),
    lost: false,
    last: lines.len() as u64,
  })
}

fn status(tick: Option<Tick>) -> Answer {
  Answer::Status(Status {
    version: "0.1.0".to_owned(),
    protocol: vi_link::PROTOCOL,
    build: Some("1.0.2.1".to_owned()),
    tick,
    scripts: vec!["a.js".to_owned(), "b.js".to_owned()],
    scripts_dir: r"E:\Larp\mods\scripts".to_owned(),
    folders: Vec::new(),
    off_dir: String::new(),
  })
}

#[test]
fn no_game_is_said_in_a_sentence_for_the_person() {
  let game = Game::new(pipe("nobody"));
  for failure in [game.status(), game.run("1", None), game.reload(), game.log(None, None)] {
    let sentence = failure.expect_err("nothing serves the pipe");
    assert!(
      sentence.starts_with("The game is not running, or the scripthook is not loaded"),
      "{sentence}"
    );
  }
}

#[test]
fn the_status_tells_a_ticking_game_from_one_that_is_not() {
  let ticking = game("ticking", |_| status(Some(Tick { frame: 900, ago_ms: 16 })));
  let text = ticking.status().expect("status");
  assert!(
    text.contains("scripthook 0.1.0 is loaded in the game, build 1.0.2.1"),
    "{text}"
  );
  assert!(
    text.contains("is running scripts: the last tick was frame 900, 16 ms ago"),
    "{text}"
  );
  assert!(
    text.contains(r"Scripts loaded from E:\Larp\mods\scripts: a.js, b.js."),
    "{text}"
  );

  let paused = game("paused", |_| {
    status(Some(Tick {
      frame: 900,
      ago_ms: 5200,
    }))
  });
  assert!(paused.status().expect("status").contains("not running scripts now"));
  let starting = game("starting", |_| status(None));
  assert!(starting.status().expect("status").contains("has not run a script yet"));
}

#[test]
fn a_run_gives_the_value_with_what_was_logged_meanwhile() {
  let log = Arc::new(Mutex::new(vec![line(1, "before")]));
  let game = game("run", move |request| {
    let mut log = log.lock().expect("no holder panics");
    match request {
      Request::Output { after } => output(&log, after),
      Request::Eval { source, timeout_ms, .. } => {
        let number = log.len() as u64 + 1;
        log.push(line(number, &format!("ran for at most {timeout_ms} ms")));
        match source.as_str() {
          "boom" => Answer::Eval(Evaluation::Threw {
            error: "Error: boom".to_owned(),
          }),
          "let = ;" => Answer::Eval(Evaluation::Rejected {
            reason: "unexpected token".to_owned(),
          }),
          "forever" => Answer::Eval(Evaluation::Running { run: Some(3) }),
          "paused" => Answer::NotTicking,
          _ => Answer::Eval(Evaluation::Returned { value: "42".to_owned() }),
        }
      }
      _ => Answer::NotTicking,
    }
  });

  let returned = game.run("40 + 2", None).expect("it returns");
  assert_eq!(
    returned,
    "Returned:\n42\n\nLogged while it ran:\n2 INFO script: ran for at most 10000 ms"
  );
  let threw = game.run("boom", Some(250)).expect_err("it throws");
  assert_eq!(
    threw,
    "Threw:\nError: boom\n\nLogged while it ran:\n3 INFO script: ran for at most 250 ms"
  );
  let rejected = game.run("let = ;", None).expect_err("it does not compile");
  assert!(
    rejected.contains("does not compile, so nothing ran: unexpected token"),
    "{rejected}"
  );
  let running = game.run("forever", Some(50)).expect("it is still running");
  assert!(running.starts_with("Still running after 50 ms."), "{running}");
  let paused = game.run("paused", None).expect_err("no tick");
  assert!(paused.starts_with("The game is not running scripts now"), "{paused}");
}

#[test]
fn a_reload_names_the_scripts_that_loaded() {
  let loaded = game("reload", |_| Answer::Reload {
    scripts: vec!["a.js".to_owned(), "b.js".to_owned()],
  });
  assert_eq!(
    loaded.reload().expect("reload"),
    "Every script was stopped, and 2 loaded again: a.js, b.js."
  );
  let none = game("reload-none", |_| Answer::Reload { scripts: Vec::new() });
  assert!(none.reload().expect("reload").contains("none that loads"));
}

#[test]
fn the_log_is_read_from_its_end_or_onward_from_a_line() {
  let lines: Vec<LogLine> = (1..=5).map(|number| line(number, &format!("line {number}"))).collect();
  let game = game("log", move |request| match request {
    Request::Output { after } => output(&lines, after),
    _ => Answer::NotTicking,
  });

  let latest = game.log(None, Some(2)).expect("the latest lines");
  assert_eq!(
    latest,
    "4 INFO script: line 4\n5 INFO script: line 5\nThe log ends at line 5. For what comes next, ask with after=5."
  );
  let onward = game.log(Some(1), Some(2)).expect("the lines after the first");
  assert!(
    onward.starts_with("2 INFO script: line 2\n3 INFO script: line 3\n"),
    "{onward}"
  );
  assert!(onward.ends_with("ask with after=3."), "{onward}");
  assert_eq!(
    game.log(Some(5), None).expect("nothing new"),
    "No lines after 5. Ask again with after=5."
  );

  let restarted = game
    .log(Some(70), Some(1))
    .expect("a number from an earlier run of the game");
  assert!(restarted.starts_with("The game has been started again"), "{restarted}");
  assert!(restarted.contains("1 INFO script: line 1\n"), "{restarted}");
}

#[test]
fn lines_the_scripthook_no_longer_has_are_said_to_be_in_the_file() {
  let game = game("lost", |_| {
    Answer::Output(Output {
      lines: vec![line(5000, "late")],
      lost: true,
      last: 5000,
    })
  });
  let text = game.log(Some(10), None).expect("the log");
  assert!(text.starts_with("Older lines are no longer in memory"), "{text}");
}
