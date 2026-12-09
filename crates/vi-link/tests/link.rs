use std::{
  fs::OpenOptions,
  io::{BufRead, BufReader, Write},
  sync::mpsc,
  thread,
  time::Duration,
};

use vi_link::{
  Answer, Client, CommandCost, Costs, Evaluation, Level, LinkError, LogLine, Output, Request, Run, ScriptCost, Server,
  Status, Tick, Timers,
};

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
    protocol: vi_link::PROTOCOL,
    build: Some("1.0.2.1".to_owned()),
    tick: Some(Tick { frame: 258, ago_ms: 16 }),
    scripts: vec!["a.js".to_owned()],
    scripts_dir: r"E:\mods\scripts".to_owned(),
    folders: Vec::new(),
    off_dir: String::new(),
  }
}

/// Costs that say what was asked: the series, the tick after `after`, and the script asked about.
fn costs(series: u64, after: u64, detail: Option<String>) -> Costs {
  let script = |name: String| ScriptCost {
    name,
    run: None,
    first_tick: after + 1,
    turns: vec![120, 4_000_000_000],
    commands: 212,
    command_micros: 2310,
    by_command: vec![CommandCost {
      name: "getEntityCoords".to_owned(),
      calls: 96,
      micros: 1120,
    }],
    timers: Timers {
      waits: 1,
      timeouts: 0,
      intervals: 1,
      ticks: 2,
    },
    memory: Some(3 << 20),
  };
  Costs {
    series,
    budget_ms: 200,
    memory_limit: 64 << 20,
    runs_memory: 5 << 20,
    first_tick: after + 1,
    frames: vec![16_700, 16_600],
    scripts: vec![script(detail.unwrap_or_else(|| "nothing asked about".to_owned()))],
    totals: vec![120, 4_000_000_000],
    runs: vec![ScriptCost {
      run: Some(Run {
        id: 12,
        name: Some("where-am-i.js".to_owned()),
      }),
      memory: None,
      ..script("<run 12>".to_owned())
    }],
  }
}

#[test]
fn each_request_reaches_the_server_and_its_answer_comes_back() {
  let client = served("round-trip", |request| match request {
    Request::Status => Answer::Status(status()),
    Request::Eval {
      source,
      timeout_ms,
      name,
    } => Answer::Eval(Evaluation::Returned {
      value: format!("{source} within {timeout_ms} as {name:?}"),
    }),
    Request::Stop { run } => Answer::Stop { stopped: run == 12 },
    Request::Result { run } => Answer::Eval(Evaluation::Returned {
      value: format!("what run {run} came to"),
    }),
    Request::Runs => Answer::Runs {
      runs: vec![Run {
        id: 12,
        name: Some("where-am-i.js".to_owned()),
      }],
    },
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
    Request::Costs { series, after, detail } => Answer::Costs(costs(series, after, detail)),
  });

  assert_eq!(client.status().expect("status"), status());
  assert_eq!(
    client
      .eval("1 +\n1", Some("sum.js"), Duration::from_millis(1500))
      .expect("eval"),
    Evaluation::Returned {
      value: "1 +\n1 within 1500 as Some(\"sum.js\")".to_owned()
    }
  );
  assert_eq!(client.reload().expect("reload"), ["a.js", "b.js"]);
  assert_eq!(client.reload_script("racing").expect("reload one"), ["a.js", "racing"]);
  assert_eq!(client.unload("racing").expect("unload"), ["all but racing"]);
  let output = client.output(41).expect("output");
  assert_eq!((output.lines[0].number, output.lost, output.last), (42, true, 42));
  assert_eq!(output.lines[0].text, "two\nlines, \"quoted\"");
  assert_eq!(
    client.costs(7, 40, Some("racing")).expect("costs"),
    costs(7, 40, Some("racing".to_owned()))
  );
  assert_eq!(
    client.costs(0, 0, None).expect("costs").scripts[0].name,
    "nothing asked about"
  );
  assert_eq!(
    (client.stop(12).expect("stop"), client.stop(3).expect("stop")),
    (true, false)
  );
  let runs = client.runs().expect("runs");
  assert_eq!((runs[0].id, runs[0].name.as_deref()), (12, Some("where-am-i.js")));
  assert_eq!(
    client.result(12).expect("result"),
    Evaluation::Returned {
      value: "what run 12 came to".to_owned()
    }
  );
}

#[test]
fn a_running_answer_without_a_run_number_still_reads() {
  let older: Evaluation = serde_json::from_str(r#"{"outcome":"running"}"#).expect("as a scripthook before it says");

  assert_eq!(older, Evaluation::Running { run: None });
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
    Evaluation::Running { run: Some(7) },
    Evaluation::Stopped,
  ];
  let answers = outcomes.clone();
  let client = served("outcomes", move |request| match request {
    Request::Eval { timeout_ms, .. } => Answer::Eval(answers[timeout_ms as usize].clone()),
    _ => Answer::NotTicking,
  });
  for (index, outcome) in outcomes.iter().enumerate() {
    let got = client
      .eval("", None, Duration::from_millis(index as u64))
      .expect("eval");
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
    matches!(client.eval("1", None, Duration::ZERO), Err(LinkError::Refused(reason)) if reason.contains("did not start"))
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
      Answer::Eval(Evaluation::Running { run: None })
    }
    _ => Answer::Reload { scripts: Vec::new() },
  });
  let slow = thread::spawn({
    let client = Client::new(pipe("slow"));
    move || client.eval("while (true) {}", None, Duration::ZERO)
  });
  for _ in 0..3 {
    assert!(client.reload().is_ok());
  }
  release.send(()).expect("the slow request is still waiting");
  assert!(matches!(slow.join().expect("no panic"), Ok(Evaluation::Running { .. })));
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

#[test]
fn a_scripthook_of_another_protocol_is_told_as_one_of_another_release() {
  let older = served("older", |_| {
    let mut status = status();
    status.version = "0.0.9".to_owned();
    status.protocol = 0;
    Answer::Status(status)
  });

  let error = older.status().expect_err("its answers are not to be trusted");

  assert!(
    matches!(&error, LinkError::Mismatch { version, protocol: 0 } if version == "0.0.9"),
    "{error:?}"
  );
  assert!(error.to_string().contains("install both from one release"), "{error}");
}

#[test]
fn a_status_from_before_the_protocol_reads_as_protocol_none() {
  let json = r#"{"version":"0.0.9","build":null,"tick":null,"scripts":[],"scripts_dir":"E:/mods/scripts"}"#;

  let status: Status = serde_json::from_str(json).expect("an older status still reads");

  assert_eq!(status.protocol, 0);
}
