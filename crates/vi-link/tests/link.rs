use std::{
  fs::OpenOptions,
  io::{BufRead, BufReader, Write},
  sync::mpsc,
  thread,
  time::Duration,
};

use vi_link::{Answer, Client, Evaluation, Level, LinkError, LogLine, Output, Request, Server, Status, Tick};

fn pipe(test: &str) -> String {
  format!(r"\\.\pipe\vi-link-test-{}-{test}", std::process::id())
}

/// A server on a pipe of the test's own, answering with `answer`, and a client of it.
fn served(test: &str, answer: impl Fn(Request) -> Answer + Send + Sync + 'static) -> Client {
  let pipe = pipe(test);
  let server = Server::bind(&pipe).expect("the pipe is free");
  thread::spawn(move || server.run(answer));
  Client::new(pipe)
}

fn status() -> Status {
  Status {
    version: "0.1.0".to_owned(),
    build: Some("1.0.2.1".to_owned()),
    tick: Some(Tick { frame: 258, ago_ms: 16 }),
    scripts: vec!["a.js".to_owned()],
    scripts_dir: r"E:\mods\scripts".to_owned(),
  }
}

#[test]
fn each_request_reaches_the_server_and_its_answer_comes_back() {
  let client = served("round-trip", |request| match request {
    Request::Status => Answer::Status(status()),
    Request::Eval { source, timeout_ms } => Answer::Eval(Evaluation::Returned {
      value: format!("{source} within {timeout_ms}"),
    }),
    Request::Reload => Answer::Reload {
      scripts: vec!["a.js".to_owned(), "b.js".to_owned()],
    },
    Request::ReloadScript { name } => Answer::Reload {
      scripts: vec!["a.js".to_owned(), name],
    },
    Request::Unload { name } => Answer::Reload {
      scripts: vec![format!("all but {name}")],
    },
    Request::Output { after } => Answer::Output(Output {
      lines: vec![LogLine {
        number: after + 1,
        level: Level::Warn,
        source: "script".to_owned(),
        text: "two\nlines, \"quoted\"".to_owned(),
      }],
      lost: true,
      last: after + 1,
    }),
  });

  assert_eq!(client.status().expect("status"), status());
  assert_eq!(
    client.eval("1 +\n1", Duration::from_millis(1500)).expect("eval"),
    Evaluation::Returned {
      value: "1 +\n1 within 1500".to_owned()
    }
  );
  assert_eq!(client.reload().expect("reload"), ["a.js", "b.js"]);
  assert_eq!(client.reload_script("racing").expect("reload one"), ["a.js", "racing"]);
  assert_eq!(client.unload("racing").expect("unload"), ["all but racing"]);
  let output = client.output(41).expect("output");
  assert_eq!((output.lines[0].number, output.lost, output.last), (42, true, 42));
  assert_eq!(output.lines[0].text, "two\nlines, \"quoted\"");
}

#[test]
fn every_outcome_of_an_evaluation_survives_the_wire() {
  let outcomes = [
    Evaluation::Returned {
      value: "123n".to_owned(),
    },
    Evaluation::Threw {
      error: "Error: no\n    at <eval>".to_owned(),
    },
    Evaluation::Rejected {
      reason: "unexpected token".to_owned(),
    },
    Evaluation::Running,
    Evaluation::Stopped,
  ];
  let answers = outcomes.clone();
  let client = served("outcomes", move |request| match request {
    Request::Eval { timeout_ms, .. } => Answer::Eval(answers[timeout_ms as usize].clone()),
    _ => Answer::NotTicking,
  });
  for (index, outcome) in outcomes.iter().enumerate() {
    let got = client.eval("", Duration::from_millis(index as u64)).expect("eval");
    assert_eq!(&got, outcome);
  }
}

#[test]
fn what_the_server_cannot_do_is_an_error_of_its_own() {
  let client = served("refusals", |request| match request {
    Request::Reload => Answer::NotTicking,
    Request::Eval { .. } => Answer::Refused {
      reason: "the script engine did not start".to_owned(),
    },
    _ => Answer::Reload { scripts: Vec::new() },
  });
  assert!(matches!(client.reload(), Err(LinkError::NotTicking)));
  assert!(
    matches!(client.eval("1", Duration::ZERO), Err(LinkError::Refused(reason)) if reason.contains("did not start"))
  );
  assert!(matches!(client.status(), Err(LinkError::UnexpectedAnswer(_))));
}

#[test]
fn no_server_is_told_apart_from_a_failure() {
  let client = Client::new(pipe("nobody"));
  assert!(matches!(client.status(), Err(LinkError::NoServer)));
}

#[test]
fn a_line_that_is_no_request_is_refused_and_the_server_goes_on() {
  let client = served("garbage", |_| Answer::NotTicking);
  let mut raw = OpenOptions::new()
    .read(true)
    .write(true)
    .open(pipe("garbage"))
    .expect("the pipe opens as a file");
  raw.write_all(b"{\"request\":\"format_c\"}\n").expect("write");
  let mut line = String::new();
  BufReader::new(&raw).read_line(&mut line).expect("read");
  assert!(line.starts_with(r#"{"answer":"refused","reason":"#), "{line}");

  assert!(matches!(client.reload(), Err(LinkError::NotTicking)));
}

#[test]
fn a_request_that_takes_long_does_not_hold_up_the_others() {
  let (release, held) = mpsc::channel::<()>();
  let held = parking(held);
  let client = served("slow", move |request| match request {
    Request::Eval { .. } => {
      held();
      Answer::Eval(Evaluation::Running)
    }
    _ => Answer::Reload { scripts: Vec::new() },
  });
  let slow = thread::spawn({
    let client = Client::new(pipe("slow"));
    move || client.eval("while (true) {}", Duration::ZERO)
  });
  for _ in 0..3 {
    assert!(client.reload().is_ok());
  }
  release.send(()).expect("the slow request is still waiting");
  assert!(matches!(slow.join().expect("no panic"), Ok(Evaluation::Running)));
}

/// A closure that blocks until `held` is sent to, usable from the server's threads.
fn parking(held: mpsc::Receiver<()>) -> impl Fn() + Send + Sync {
  let held = std::sync::Mutex::new(held);
  move || {
    held
      .lock()
      .expect("no holder panics")
      .recv()
      .expect("the test releases it");
  }
}

#[test]
fn a_pipe_has_one_server() {
  let pipe = pipe("taken");
  let _first = Server::bind(&pipe).expect("the pipe is free");
  assert!(Server::bind(&pipe).is_err());
}
