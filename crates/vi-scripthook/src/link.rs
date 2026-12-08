//! The scripthook's end of the link (`vi-link`). The pipe's threads never touch the engine or the game: what needs
//! them is queued as a job for the tick, and `status` and `output` are answered from what the tick and the log left
//! in memory, so they work while the game is loading or paused.

use std::{
  path::Path,
  sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, RecvTimeoutError, Sender},
  },
  thread,
  time::{Duration, Instant},
};

use parking_lot::Mutex;
use tracing::{error, info};
use vi_link::{Answer, Evaluation, PIPE, Request, Server, Status, Tick};

use crate::logging;

/// A job the tick has not taken in this time is withdrawn: the game is not running scripts.
const PICK_UP: Duration = Duration::from_secs(2);
/// A reload is done within the tick that takes it.
const RELOAD: Duration = Duration::from_secs(30);

pub enum Work {
  Eval(String),
  Reload,
  ReloadScript(String),
  Unload(String),
}

/// What the tick tells the request that waits on a job.
enum Note {
  Taken,
  Done(Answer),
}

struct Job {
  work: Work,
  /// Set by whichever comes first: the tick taking the job, or its request giving up on it.
  claimed: Arc<AtomicBool>,
  notes: Sender<Note>,
}

pub struct Reply(Sender<Note>);

impl Reply {
  pub fn send(self, answer: Answer) {
    if let Err(mpsc::SendError(Note::Done(answer))) = self.0.send(Note::Done(answer)) {
      info!(?answer, "the request this answers has stopped waiting");
    }
  }
}

#[derive(Default)]
struct Snapshot {
  build: Option<&'static str>,
  tick: Option<(i32, Instant)>,
  scripts: Vec<String>,
}

/// The tick's end: the jobs to do, and where to leave what `status` tells.
pub struct Inbox {
  jobs: Receiver<Job>,
  snapshot: Arc<Mutex<Snapshot>>,
}

impl Inbox {
  /// The next job that is still wanted, without waiting for one.
  pub fn next_job(&self) -> Option<(Work, Reply)> {
    loop {
      let job = self.jobs.try_recv().ok()?;
      let taken = !job.claimed.swap(true, Ordering::AcqRel);
      // A job whose request is gone, with the thread that made it, is left undone.
      if taken && job.notes.send(Note::Taken).is_ok() {
        return Some((job.work, Reply(job.notes)));
      }
    }
  }

  pub fn note_build(&self, version: Option<&'static str>) {
    self.snapshot.lock().build = version;
  }

  pub fn note_tick(&self, frame: i32) {
    self.snapshot.lock().tick = Some((frame, Instant::now()));
  }

  pub fn note_scripts(&self, scripts: &[String]) {
    self.snapshot.lock().scripts = scripts.to_vec();
  }
}

struct Desk {
  jobs: Sender<Job>,
  snapshot: Arc<Mutex<Snapshot>>,
  scripts_dir: String,
}

/// Opens the pipe and answers it from threads of its own. Without the pipe nothing can drive the scripthook from
/// outside, which is logged; the scripts run all the same.
pub fn start(scripts_dir: &Path) -> Inbox {
  let snapshot = Arc::new(Mutex::new(Snapshot::default()));
  let (jobs, inbox) = mpsc::channel();
  let desk = Desk {
    jobs,
    snapshot: snapshot.clone(),
    scripts_dir: scripts_dir.display().to_string(),
  };
  match Server::bind(PIPE) {
    Ok(server) => {
      info!(pipe = PIPE, "link open");
      thread::spawn(move || {
        let error = server.run(move |request| desk.answer(request));
        error!(%error, "the link stopped");
      });
    }
    Err(error) => error!(%error, pipe = PIPE, "link not open"),
  }
  Inbox { jobs: inbox, snapshot }
}

fn reload_unfinished() -> Answer {
  Answer::Refused {
    reason: "the reload did not finish".to_owned(),
  }
}

impl Desk {
  fn answer(&self, request: Request) -> Answer {
    match request {
      Request::Status => Answer::Status(self.status()),
      Request::Output { after } => Answer::Output(logging::after(after)),
      Request::Reload => self.ask(Work::Reload, RELOAD, reload_unfinished),
      Request::ReloadScript { name } => self.ask(Work::ReloadScript(name), RELOAD, reload_unfinished),
      Request::Unload { name } => self.ask(Work::Unload(name), RELOAD, reload_unfinished),
      Request::Eval { source, timeout_ms } => {
        let patience = Duration::from_millis(timeout_ms);
        self.ask(Work::Eval(source), patience, || Answer::Eval(Evaluation::Running))
      }
    }
  }

  fn status(&self) -> Status {
    let snapshot = self.snapshot.lock();
    Status {
      version: env!("CARGO_PKG_VERSION").to_owned(),
      build: snapshot.build.map(str::to_owned),
      tick: snapshot.tick.map(|(frame, at)| Tick {
        frame,
        ago_ms: at.elapsed().as_millis() as u64,
      }),
      scripts: snapshot.scripts.clone(),
      scripts_dir: self.scripts_dir.clone(),
    }
  }

  /// Has the tick do `work`, and waits `patience` for its answer once the tick has taken it; `late` is the answer
  /// after that.
  fn ask(&self, work: Work, patience: Duration, late: impl FnOnce() -> Answer) -> Answer {
    let (notes, noted) = mpsc::channel();
    let claimed = Arc::new(AtomicBool::new(false));
    let job = Job {
      work,
      claimed: claimed.clone(),
      notes,
    };
    if self.jobs.send(job).is_err() {
      return Answer::NotTicking;
    }
    match noted.recv_timeout(PICK_UP) {
      Ok(Note::Taken) => {}
      Ok(Note::Done(answer)) => return answer,
      Err(RecvTimeoutError::Disconnected) => return Answer::NotTicking,
      Err(RecvTimeoutError::Timeout) => {
        if !claimed.swap(true, Ordering::AcqRel) {
          return Answer::NotTicking;
        }
      }
    }
    loop {
      match noted.recv_timeout(patience) {
        // The tick took the job as the wait for that ran out: the wait for its answer starts here.
        Ok(Note::Taken) => {}
        Ok(Note::Done(answer)) => return answer,
        Err(RecvTimeoutError::Timeout) => return late(),
        Err(RecvTimeoutError::Disconnected) => return Answer::NotTicking,
      }
    }
  }
}
