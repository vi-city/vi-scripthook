//! The scripthook's settings: `vi_scripthook_conf.toml` beside it, written with the defaults when it is not there.

use std::{
  fmt, fs, io,
  path::{Path, PathBuf},
  time::Duration,
};

use serde::Deserialize;
use vi_js::{Folder, Folders};

pub const FILE: &str = "vi_scripthook_conf.toml";
/// The file as it is written when there is none: every setting, at its default, with what it does.
pub const DEFAULT: &str = include_str!("default_conf.toml");
/// Longer than this, a turn of a script would stall the game for all to see.
const LONGEST_BUDGET_MS: u64 = 10_000;
/// The function keys Windows has.
const FUNCTION_KEYS: u8 = 24;
/// What the name of a named pipe of this machine starts with.
const PIPE_PREFIX: &str = r"\\.\pipe\";

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
  pub scripts: Scripts,
  pub log: Log,
  pub mcp: Mcp,
  pub link: Link,
  pub ui: Ui,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Scripts {
  /// The folders the scripts are taken from, in order.
  pub folder: Vec<ScriptFolder>,
  /// `F11`, or empty for none.
  pub reload_key: String,
  pub budget_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScriptFolder {
  pub dir: PathBuf,
  /// The scripts taken from it, by name; all of them without.
  pub only: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Log {
  pub file: PathBuf,
  pub level: Level,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
  Error,
  Warn,
  Info,
  Debug,
  Trace,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Mcp {
  pub enabled: bool,
  pub port: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Link {
  /// The named pipe the scripthook serves, and the MCP server it starts asks.
  pub pipe: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Ui {
  pub enabled: bool,
}

impl Default for Ui {
  fn default() -> Self {
    Self { enabled: true }
  }
}

impl Default for Link {
  fn default() -> Self {
    Self {
      pipe: vi_link::PIPE.to_owned(),
    }
  }
}

impl Default for Scripts {
  fn default() -> Self {
    Self {
      folder: vec![ScriptFolder {
        dir: PathBuf::from("scripts"),
        only: None,
      }],
      reload_key: "F11".to_owned(),
      budget_ms: 200,
    }
  }
}

impl Default for Log {
  fn default() -> Self {
    Self {
      file: PathBuf::from("vi_scripthook.log"),
      level: Level::Info,
    }
  }
}

impl Default for Mcp {
  fn default() -> Self {
    Self {
      enabled: true,
      port: vi_link::MCP_PORT,
    }
  }
}

impl Config {
  /// Reads the settings from `text`, as the file holds them. `Err` says what is wrong, for the person to mend.
  pub fn parse(text: &str) -> Result<Self, ConfigError> {
    let config: Self = toml::from_str(text).map_err(|error| ConfigError::Unreadable(error.to_string()))?;
    config.reload_key()?;
    if config.scripts.folder.is_empty() {
      return Err(ConfigError::NoFolder);
    }
    if !(1..=LONGEST_BUDGET_MS).contains(&config.scripts.budget_ms) {
      return Err(ConfigError::Budget(config.scripts.budget_ms));
    }
    if config.mcp.port == 0 {
      return Err(ConfigError::Port);
    }
    if !config.link.pipe.starts_with(PIPE_PREFIX) || config.link.pipe.len() == PIPE_PREFIX.len() {
      return Err(ConfigError::Pipe(config.link.pipe));
    }
    Ok(config)
  }

  /// The function key that reloads the scripts, by its number: 11 for F11. `None` for none.
  pub fn reload_key(&self) -> Result<Option<u8>, ConfigError> {
    let key = self.scripts.reload_key.trim();
    if key.is_empty() {
      return Ok(None);
    }
    let number = key
      .strip_prefix(['F', 'f'])
      .and_then(|number| number.parse::<u8>().ok())
      .filter(|number| (1..=FUNCTION_KEYS).contains(number));
    number.map(Some).ok_or_else(|| ConfigError::Key(key.to_owned()))
  }

  /// The folders the scripts are taken from, each from `home`, the settings' folder, unless it is absolute. The
  /// list of the scripts turned off is kept in `home`, for all of them.
  pub fn folders(&self, home: &Path) -> Folders {
    let folders = self.scripts.folder.iter().map(|folder| Folder {
      // Through its parts, so that `a/b` in the settings and `a` are one path, shown one way.
      dir: home.join(&folder.dir).components().collect(),
      only: folder.only.clone(),
    });
    Folders {
      folders: folders.collect(),
      off_dir: home.to_owned(),
    }
  }

  pub fn budget(&self) -> Duration {
    Duration::from_millis(self.scripts.budget_ms)
  }
}

/// What reading the settings of the folder came to.
#[derive(Debug)]
pub enum Loaded {
  Read(Config),
  /// There were none: the file was written with the defaults, which are used.
  Written(Config),
  /// The file could not be read or is wrong; the defaults are used.
  Defaults(ConfigError),
}

impl Loaded {
  pub fn config(&self) -> Config {
    match self {
      Self::Read(config) | Self::Written(config) => config.clone(),
      Self::Defaults(_) => Config::default(),
    }
  }
}

/// The settings of `dir`, the scripthook's folder.
pub fn load(dir: &Path) -> Loaded {
  let path = dir.join(FILE);
  match fs::read_to_string(&path) {
    Ok(text) => match Config::parse(&text) {
      Ok(config) => Loaded::Read(config),
      Err(error) => Loaded::Defaults(error),
    },
    Err(error) if error.kind() == io::ErrorKind::NotFound => match fs::write(&path, DEFAULT) {
      Ok(()) => Loaded::Written(Config::default()),
      Err(error) => Loaded::Defaults(ConfigError::Io(error)),
    },
    Err(error) => Loaded::Defaults(ConfigError::Io(error)),
  }
}

#[derive(Debug)]
pub enum ConfigError {
  Io(io::Error),
  Unreadable(String),
  Key(String),
  Budget(u64),
  Port,
  Pipe(String),
  NoFolder,
}

impl fmt::Display for ConfigError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Io(error) => write!(f, "{FILE} could not be read or written: {error}"),
      Self::Unreadable(message) => write!(f, "{FILE} is not as it should be: {message}"),
      Self::Key(key) => write!(
        f,
        "{FILE}: reload_key \"{key}\" is no key: it is F1 to F24, or \"\" for none"
      ),
      Self::Budget(ms) => write!(f, "{FILE}: budget_ms {ms} is not between 1 and {LONGEST_BUDGET_MS}"),
      Self::Port => write!(f, "{FILE}: port 0 is no port"),
      Self::NoFolder => write!(f, "{FILE}: [scripts] names no folder to take scripts from"),
      Self::Pipe(pipe) => write!(
        f,
        "{FILE}: pipe \"{pipe}\" is no pipe's name: it starts with {PIPE_PREFIX}"
      ),
    }
  }
}

impl std::error::Error for ConfigError {}
