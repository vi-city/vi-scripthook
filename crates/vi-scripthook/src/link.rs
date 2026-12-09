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
use vi_js::Folders;
use vi_link::{
  Answer, CommandCost, Costs, Evaluation, Request, Run, ScriptCost, ScriptFolder, Server, Status, Tick, Timers,
};

use crate::logging;

/// A job the tick has not taken in this time is withdrawn: the game is not running scripts.
const PICK_UP: Duration = Duration::from_secs(2);
/// A reload is done within the tick that takes it.
const RELOAD: Duration = Duration::from_secs(30);
/// So are the costs read, the runs listed, and a run stopped.
const COSTS: Duration = Duration::from_secs(2);

pub enum Work {
  Eval {
    source: String,
    name: Option<String>,
  },
  Stop(u32),
  Runs,
  /// What the run of this number came to, after its `Eval` stopped waiting.
  Result(u32),
  Reload,
  ReloadScript(String),
  Unload(String),
  Costs {
    series: u64,
    after: u64,
    detail: Option<String>,
  },
}

/// What the tick tells the request that waits on a job.
enum Note {
  Taken,
  /// Code run on request was started under this number: what the request says if it stops waiting first.
  Started(u32),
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
    if let Some(answer) = self.try_send(answer) {
      info!(?answer, "the request this answers has stopped waiting");
    }
  }

  /// Gives the answer back when its request has stopped waiting.
  pub fn try_send(self, answer: Answer) -> Option<Answer> {
    match self.0.send(Note::Done(answer)) {
      Ok(()) => None,
      Err(mpsc::SendError(Note::Done(answer))) => Some(answer),
      Err(mpsc::SendError(_)) => unreachable!("what was sent was a `Done`"),
    }
  }

  /// Tells the waiting request the number the code it asked for runs under.
  pub fn started(&self, run: u32) {
    // A request that has stopped waiting no longer needs it.
    let _ = self.0.send(Note::Started(run));
  }
}

#[derive(Default)]
struct Snapshot {
  build: Option<&'static str>,
  tick: Option<(i32, Instant)>,
  scripts: Vec<String>,
  folders: Vec<ScriptFolder>,
  off_dir: String,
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

  /// The folders the scripts are taken from now: they are read again at every reload.
  pub fn note_folders(&self, folders: &Folders) {
    note_folders(&mut self.snapshot.lock(), folders);
  }
}

struct Desk {
  jobs: Sender<Job>,
  snapshot: Arc<Mutex<Snapshot>>,
}

fn note_folders(snapshot: &mut Snapshot, folders: &Folders) {
  let shown = |path: &Path| path.display().to_string();
  snapshot.folders = folders
    .folders
    .iter()
    .map(|folder| ScriptFolder {
      dir: shown(&folder.dir),
      only: folder.only.clone(),
    })
    .collect();
  snapshot.off_dir = shown(&folders.off_dir);
}

/// Opens the pipe and answers it from threads of its own. Without the pipe nothing can drive the scripthook from
/// outside, which is logged; the scripts run all the same.
pub fn start(folders: &Folders, pipe: &str) -> Inbox {
  let snapshot = Arc::new(Mutex::new(Snapshot::default()));
  note_folders(&mut snapshot.lock(), folders);
  let (jobs, inbox) = mpsc::channel();
  let desk = Desk {
    jobs,
    snapshot: snapshot.clone(),
  };
  match Server::bind(pipe) {
    Ok(server) => {
      info!(pipe, "link open");
      thread::spawn(move || {
        let error = server.run(move |request| desk.answer(request));
        error!(%error, "the link stopped");
      });
    }
    Err(error) => error!(%error, pipe, "link not open"),
  }
  Inbox { jobs: inbox, snapshot }
}

/// The engine's runs that are not over, as the link tells them.
pub fn runs(runs: Vec<vi_js::Run>) -> Answer {
  let runs = runs.into_iter();
  Answer::Runs {
    runs: runs
      .map(|run| Run {
        id: run.id,
        name: run.name,
      })
      .collect(),
  }
}

/// The engine's costs, as the link tells them.
pub fn costs(costs: vi_js::Costs) -> Answer {
  let script = |cost: vi_js::ScriptCost| ScriptCost {
    name: cost.name,
    run: cost.run.map(|run| Run {
      id: run.id,
      name: run.name,
    }),
    first_tick: cost.first_tick,
    turns: cost.turns,
    commands: cost.commands,
    command_micros: cost.command_micros,
    by_command: cost
      .by_command
      .into_iter()
      .map(|command| CommandCost {
        name: command.name,
        calls: command.calls,
        micros: command.micros,
      })
      .collect(),
    timers: Timers {
      waits: cost.timers.waits,
      timeouts: cost.timers.timeouts,
      intervals: cost.timers.intervals,
      ticks: cost.timers.ticks,
    },
    memory: cost.memory,
  };
  Answer::Costs(Costs {
    series: costs.series,
    budget_ms: u64::try_from(costs.budget.as_millis()).unwrap_or(u64::MAX),
    memory_limit: costs.memory_limit,
    runs_memory: costs.runs_memory,
    first_tick: costs.first_tick,
    frames: costs.frames,
    totals: costs.totals,
    scripts: costs.scripts.into_iter().map(script).collect(),
    runs: costs.runs.into_iter().map(script).collect(),
  })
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
      Request::Reload => self.ask(Work::Reload, RELOAD, |_| reload_unfinished()),
      Request::ReloadScript { name } => self.ask(Work::ReloadScript(name), RELOAD, |_| reload_unfinished()),
      Request::Unload { name } => self.ask(Work::Unload(name), RELOAD, |_| reload_unfinished()),
      Request::Costs { series, after, detail } => {
        let work = Work::Costs { series, after, detail };
        self.ask(work, COSTS, |_| Answer::Refused {
          reason: "the costs were not read".to_owned(),
        })
      }
      Request::Eval {
        source,
        timeout_ms,
        name,
      } => {
        let patience = Duration::from_millis(timeout_ms);
        self.ask(Work::Eval { source, name }, patience, |run| {
          Answer::Eval(Evaluation::Running { run })
        })
      }
      Request::Result { run } => self.ask(Work::Result(run), COSTS, |_| Answer::Refused {
        reason: "the result was not looked up".to_owned(),
      }),
      Request::Stop { run } => self.ask(Work::Stop(run), COSTS, |_| Answer::Refused {
        reason: "the run was not stopped".to_owned(),
      }),
      Request::Runs => self.ask(Work::Runs, COSTS, |_| Answer::Refused {
        reason: "the runs were not listed".to_owned(),
      }),
    }
  }

  fn status(&self) -> Status {
    let snapshot = self.snapshot.lock();
    Status {
      version: env!("CARGO_PKG_VERSION").to_owned(),
      protocol: vi_link::PROTOCOL,
      build: snapshot.build.map(str::to_owned),
      tick: snapshot.tick.map(|(frame, at)| Tick {
        frame,
        ago_ms: at.elapsed().as_millis() as u64,
      }),
      scripts: snapshot.scripts.clone(),
      scripts_dir: snapshot
        .folders
        .first()
        .map(|folder| folder.dir.clone())
        .unwrap_or_default(),
      folders: snapshot.folders.clone(),
      off_dir: snapshot.off_dir.clone(),
    }
  }

  /// Has the tick do `work`, and waits `patience` for its answer once the tick has taken it; `late` is the answer
  /// after that, given the number the tick started the code under, for code run on request.
  fn ask(&self, work: Work, patience: Duration, late: impl FnOnce(Option<u32>) -> Answer) -> Answer {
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
    let mut started = None;
    match noted.recv_timeout(PICK_UP) {
      Ok(Note::Taken) => {}
      Ok(Note::Started(run)) => started = Some(run),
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
        Ok(Note::Started(run)) => started = Some(run),
        Ok(Note::Done(answer)) => return answer,
        Err(RecvTimeoutError::Timeout) => return late(started),
        Err(RecvTimeoutError::Disconnected) => return Answer::NotTicking,
      }
    }
  }
}
