use std::{
  env,
  io::{self, Write},
  process::{Command, Stdio},
  thread,
  time::{Duration, Instant},
};

use vi_process::child;

/// Not a test of its own: the process that starts a child and ends, run by the test below.
#[test]
#[ignore = "run by a_bound_child_ends_with_the_process_that_started_it"]
fn start_a_child_that_would_run_for_a_minute() {
  let mut lasting = Command::new("ping");
  lasting.args(["-n", "60", "127.0.0.1"]).stdout(Stdio::null());
  let id = child::spawn_bound(&mut lasting).expect("the child starts");
  writeln!(io::stdout(), "child={id}").expect("the test that runs this reads its output");
}

fn is_running(process: u32) -> bool {
  let listed = Command::new("tasklist")
    .args(["/FI", &format!("PID eq {process}"), "/NH", "/FO", "CSV"])
    .output()
    .expect("tasklist runs");
  String::from_utf8_lossy(&listed.stdout).contains(&format!("\"{process}\""))
}

#[test]
fn a_bound_child_ends_with_the_process_that_started_it() {
  let parent = Command::new(env::current_exe().expect("the test knows its own program"))
    .args([
      "--exact",
      "start_a_child_that_would_run_for_a_minute",
      "--ignored",
      "--nocapture",
    ])
    .output()
    .expect("the test program runs again");
  let said = String::from_utf8_lossy(&parent.stdout);
  let child: u32 = said
    .lines()
    .find_map(|line| line.strip_prefix("child="))
    .and_then(|id| id.trim().parse().ok())
    .unwrap_or_else(|| panic!("the parent names its child: {said}"));

  let deadline = Instant::now() + Duration::from_secs(10);
  while is_running(child) {
    assert!(
      Instant::now() < deadline,
      "process {child} outlived the one that started it"
    );
    thread::sleep(Duration::from_millis(100));
  }
}

#[test]
fn a_bound_child_runs_while_the_process_that_started_it_does() {
  let mut lasting = Command::new("ping");
  lasting.args(["-n", "5", "127.0.0.1"]).stdout(Stdio::null());
  let id = child::spawn_bound(&mut lasting).expect("the child starts");
  assert!(is_running(id));
}

#[test]
fn a_program_that_is_not_there_is_an_error() {
  assert!(child::spawn_bound(&mut Command::new("no-such-program-anywhere")).is_err());
}
