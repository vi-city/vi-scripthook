use std::{
  fmt,
  io::{self, BufRead, BufReader, Read, Write},
  sync::Arc,
  thread,
  time::Duration,
};

use interprocess::{
  ConnectWaitMode,
  os::windows::{
    ToWtf16,
    named_pipe::{DuplexPipeStream, PipeListener, PipeListenerOptions, pipe_mode::Bytes},
    security_descriptor::SecurityDescriptor,
  },
};
use tracing::debug;

use crate::message::{Answer, Costs, Evaluation, Output, Request, Run, Status};

/// The pipe the scripthook serves in the game's process.
pub const PIPE: &str = r"\\.\pipe\vi-scripthook";
/// The version of the requests and answers. One more whenever one of them changes in a way the other side would
/// misread, so that a program and a scripthook of different releases say so instead.
pub const PROTOCOL: u32 = 2;
/// The port of this machine on which the scripthook starts the MCP server, itself a client of the pipe.
pub const MCP_PORT: u16 = 46829;

/// Full access for the pipe's owner, who is the user the server runs as, and none for anyone else. Windows' own
/// default would let every user and the anonymous account open the pipe for reading.
const OWNER_ONLY: &str = "D:P(A;;GA;;;OW)";
/// A script is a few kilobytes; nothing a client sends in good faith comes near this.
const LONGEST_REQUEST: u64 = 16 << 20;
/// Every instance of the pipe is taken only between a connection and the server's next `accept`.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

type Stream = DuplexPipeStream<Bytes>;

pub struct Server {
  listener: PipeListener<Bytes, Bytes>,
}

impl Server {
  /// Takes the pipe `pipe`, which no other server may hold. Clients can connect from here on, and are answered
  /// once [`Server::run`] is called.
  pub fn bind(pipe: &str) -> io::Result<Self> {
    let owner_only = OWNER_ONLY.to_wtf_16().map_err(io::Error::other)?;
    let listener = PipeListenerOptions::new()
      .path(pipe)
      .accept_remote(false)
      .security_descriptor(Some(SecurityDescriptor::deserialize(&owner_only)?))
      .create_duplex::<Bytes>()?;
    Ok(Self { listener })
  }

  /// Answers every request with `answer`, each connection on a thread of its own, since an answer may take as long
  /// as a script runs. Returns why it stopped accepting connections.
  pub fn run(self, answer: impl Fn(Request) -> Answer + Send + Sync + 'static) -> io::Error {
    let answer = Arc::new(answer);
    loop {
      let stream = match self.listener.accept() {
        Ok(stream) => stream,
        Err(error) => return error,
      };
      let answer = answer.clone();
      thread::spawn(move || {
        if let Err(error) = converse(&stream, &*answer) {
          debug!(%error, "a client of the link went away before its answer");
        }
      });
    }
  }
}

fn converse(stream: &Stream, answer: &dyn Fn(Request) -> Answer) -> io::Result<()> {
  let mut line = String::new();
  BufReader::new(stream.take(LONGEST_REQUEST)).read_line(&mut line)?;
  let answer = match serde_json::from_str(&line) {
    Ok(request) => answer(request),
    Err(error) => Answer::Refused {
      reason: format!("the request is not one the link knows: {error}"),
    },
  };
  let mut text = serde_json::to_string(&answer).map_err(io::Error::other)?;
  text.push('\n');
  let mut stream = stream;
  stream.write_all(text.as_bytes())
}

#[derive(Debug)]
pub enum LinkError {
  /// Nothing serves the pipe: the game is not running, or the scripthook is not loaded in it.
  NoServer,
  Io(io::Error),
  /// The answer is not one the request has.
  UnexpectedAnswer(String),
  /// The game is not running scripts now, so the request was not started.
  NotTicking,
  Refused(String),
  /// The scripthook speaks another `PROTOCOL`: it and this program are from different releases.
  Mismatch {
    version: String,
    protocol: u32,
  },
}

impl fmt::Display for LinkError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      LinkError::NoServer => f.write_str("the game is not running, or the scripthook is not loaded in it"),
      LinkError::Io(error) => write!(f, "the link to the scripthook failed: {error}"),
      LinkError::UnexpectedAnswer(answer) => write!(f, "the scripthook answered something else: {answer}"),
      LinkError::NotTicking => f.write_str("the game is not running scripts now (it is loading or paused)"),
      LinkError::Refused(reason) => write!(f, "the scripthook refused: {reason}"),
      LinkError::Mismatch { version, .. } => write!(
        f,
        "the scripthook in the game ({version}) is from another release than this program ({}): install both from \
         one release",
        env!("CARGO_PKG_VERSION")
      ),
    }
  }
}

impl std::error::Error for LinkError {}

pub struct Client {
  pipe: String,
}

impl Client {
  pub fn new(pipe: impl Into<String>) -> Self {
    Self { pipe: pipe.into() }
  }

  /// `Err(Mismatch)` for a scripthook of another `PROTOCOL`: what it would answer to the other requests is not to be
  /// trusted.
  pub fn status(&self) -> Result<Status, LinkError> {
    match self.request(&Request::Status)? {
      Answer::Status(status) if status.protocol == PROTOCOL => Ok(status),
      Answer::Status(status) => Err(LinkError::Mismatch {
        version: status.version,
        protocol: status.protocol,
      }),
      other => Err(unexpected(other)),
    }
  }

  /// What the run `run` came to, which an `eval` that stopped waiting told as `Running`.
  pub fn result(&self, run: u32) -> Result<Evaluation, LinkError> {
    match self.request(&Request::Result { run })? {
      Answer::Eval(evaluation) => Ok(evaluation),
      other => Err(unexpected(other)),
    }
  }

  /// Runs `source` in the game and waits up to `timeout` for it to finish. `name` is what the run is called while it
  /// lasts, where the costs are told.
  pub fn eval(&self, source: &str, name: Option<&str>, timeout: Duration) -> Result<Evaluation, LinkError> {
    let request = Request::Eval {
      source: source.to_owned(),
      timeout_ms: u64::try_from(timeout.as_millis()).unwrap_or(u64::MAX),
      name: name.map(str::to_owned),
    };
    match self.request(&request)? {
      Answer::Eval(evaluation) => Ok(evaluation),
      other => Err(unexpected(other)),
    }
  }

  /// Returns the scripts that loaded.
  pub fn reload(&self) -> Result<Vec<String>, LinkError> {
    match self.request(&Request::Reload)? {
      Answer::Reload { scripts } => Ok(scripts),
      other => Err(unexpected(other)),
    }
  }

  /// Loads one script again, or for the first time. Returns the scripts loaded after it.
  pub fn reload_script(&self, name: &str) -> Result<Vec<String>, LinkError> {
    self.scripts_after(&Request::ReloadScript { name: name.to_owned() })
  }

  /// Takes one script out. Returns the scripts loaded after it.
  pub fn unload(&self, name: &str) -> Result<Vec<String>, LinkError> {
    self.scripts_after(&Request::Unload { name: name.to_owned() })
  }

  fn scripts_after(&self, request: &Request) -> Result<Vec<String>, LinkError> {
    match self.request(request)? {
      Answer::Reload { scripts } => Ok(scripts),
      other => Err(unexpected(other)),
    }
  }

  pub fn output(&self, after: u64) -> Result<Output, LinkError> {
    match self.request(&Request::Output { after })? {
      Answer::Output(output) => Ok(output),
      other => Err(unexpected(other)),
    }
  }

  /// What the scripts cost since the tick `after` of the measuring `series`; zeros for all there is. `detail` names
  /// the script whose commands are told one by one too.
  pub fn costs(&self, series: u64, after: u64, detail: Option<&str>) -> Result<Costs, LinkError> {
    let request = Request::Costs {
      series,
      after,
      detail: detail.map(str::to_owned),
    };
    match self.request(&request)? {
      Answer::Costs(costs) => Ok(costs),
      other => Err(unexpected(other)),
    }
  }

  /// Stops the code run on request under the number `run`. Whether there was such a run, not over yet.
  pub fn stop(&self, run: u32) -> Result<bool, LinkError> {
    match self.request(&Request::Stop { run })? {
      Answer::Stop { stopped } => Ok(stopped),
      other => Err(unexpected(other)),
    }
  }

  /// The code run on request that is not over.
  pub fn runs(&self) -> Result<Vec<Run>, LinkError> {
    match self.request(&Request::Runs)? {
      Answer::Runs { runs } => Ok(runs),
      other => Err(unexpected(other)),
    }
  }

  /// One connection: the request as a line of JSON, the answer as another.
  pub fn request(&self, request: &Request) -> Result<Answer, LinkError> {
    let wait = ConnectWaitMode::Timeout(CONNECT_TIMEOUT);
    let stream =
      Stream::connect_by_path_with_wait_mode(self.pipe.as_str(), wait).map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => LinkError::NoServer,
        _ => LinkError::Io(error),
      })?;
    let mut text = serde_json::to_string(request).map_err(|error| LinkError::Io(io::Error::other(error)))?;
    text.push('\n');
    (&stream).write_all(text.as_bytes()).map_err(LinkError::Io)?;

    let mut line = String::new();
    BufReader::new(&stream).read_line(&mut line).map_err(LinkError::Io)?;
    serde_json::from_str(&line).map_err(|_| LinkError::UnexpectedAnswer(line.trim_end().to_owned()))
  }
}

fn unexpected(answer: Answer) -> LinkError {
  match answer {
    Answer::NotTicking => LinkError::NotTicking,
    Answer::Refused { reason } => LinkError::Refused(reason),
    other => LinkError::UnexpectedAnswer(format!("{other:?}")),
  }
}
