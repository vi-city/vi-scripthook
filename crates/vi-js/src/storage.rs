//! `localStorage`: text a script keeps under keys of its own, from one run of the game to the next. Each script has
//! its own: a table named after it in one database (redb), the file `storage.redb` beside the list of the scripts
//! turned off. The runs of code on request share a table.
//!
//! What a script sets is in memory at once, where it is read from, and in the database later: the keys that changed
//! are written together at the end of a tick, a second at least after the last time, and when the last engine that
//! has the table open goes. The game waits for the tick, a script may set a key every frame, and a commit waits for
//! the disk.

use std::{
  collections::{BTreeMap, BTreeSet},
  fmt,
  path::PathBuf,
  sync::{Arc, Weak},
  time::{Duration, Instant},
};

use parking_lot::Mutex;
use redb::{Database, ReadableDatabase, ReadableTable, TableDefinition, TableError};
use rquickjs::{Ctx, Exception, Function, Object};
use tracing::error;

use crate::scripts::Registry;

/// How many bytes a script may keep, its keys and its values together, as UTF-8.
pub const LIMIT: usize = 1 << 20;
/// No script can be named so: it is no `.js` file and no folder.
pub const FILE: &str = "storage.redb";
const SAVE_EVERY: Duration = Duration::from_secs(1);
/// The table of code run on request, which no script's can be: a script's is named after a file or a folder, and
/// neither has such a name.
const OF_RUNS: &str = "<run on request>";

const SOURCE: &str = r#"
((kept) => {
  // A property set on it would be kept nowhere: it throws, in code that is no module too.
  const refuse = () => {
    throw new TypeError("localStorage has no keys as properties: use setItem and getItem");
  };
  const storage = {
    get length() {
      return kept.length();
    },
    key: (index) => kept.key(index >>> 0) ?? null,
    getItem: (key) => kept.get(`${key}`) ?? null,
    setItem: (key, value) => {
      if (kept.set(`${key}`, `${value}`)) return;
      const why = `localStorage keeps ${kept.limit} bytes for a script, its keys and values together: this is more`;
      throw new DOMException(why, "QuotaExceededError");
    },
    removeItem: (key) => kept.remove(`${key}`),
    clear: () => kept.clear(),
  };
  globalThis.localStorage = new Proxy(storage, { set: refuse, defineProperty: refuse, deleteProperty: refuse });
})
"#;

#[derive(Debug)]
pub enum StorageError {
  /// The scripts are of no folder, so there is nowhere to keep anything.
  NoFolder,
  Database {
    file: PathBuf,
    error: Box<redb::Error>,
  },
}

impl fmt::Display for StorageError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::NoFolder => f.write_str("localStorage: the scripts are of no folder here, so nothing can be kept"),
      Self::Database { file, error } => write!(f, "localStorage: {} could not be read: {error}", file.display()),
    }
  }
}

impl std::error::Error for StorageError {}

/// What is open. A database once: redb opens a file once in a process. A table's items once too, however many
/// engines have them: a script loaded again reads what its engine before it set, whether or not that one is gone
/// and has saved.
struct Open {
  databases: BTreeMap<PathBuf, Weak<Database>>,
  kept: BTreeMap<(PathBuf, String), Weak<Mutex<Kept>>>,
}

static OPEN: Mutex<Open> = Mutex::new(Open {
  databases: BTreeMap::new(),
  kept: BTreeMap::new(),
});

fn open(file: PathBuf, table: &str) -> Result<Arc<Mutex<Kept>>, StorageError> {
  let mut open = OPEN.lock();
  let known = (file, table.to_owned());
  if let Some(kept) = open.kept.get(&known).and_then(Weak::upgrade) {
    return Ok(kept);
  }
  let failed = |error: redb::Error| StorageError::Database {
    file: known.0.clone(),
    error: Box::new(error),
  };
  let database = match open.databases.get(&known.0).and_then(Weak::upgrade) {
    Some(database) => database,
    None => {
      let database = Database::create(&known.0).map_err(|error| failed(error.into()))?;
      let database = Arc::new(database);
      open.databases.insert(known.0.clone(), Arc::downgrade(&database));
      database
    }
  };
  let kept = Kept::read(database, table.to_owned()).map_err(failed)?;
  let kept = Arc::new(Mutex::new(kept));
  open.kept.retain(|_, kept| kept.strong_count() > 0);
  open.kept.insert(known, Arc::downgrade(&kept));
  Ok(kept)
}

/// What one table holds, and which of it the database does not have yet.
struct Kept {
  database: Arc<Database>,
  table: String,
  items: BTreeMap<String, String>,
  bytes: usize,
  /// The keys set or removed since the last saving.
  changed: BTreeSet<String>,
  saved: Option<Instant>,
}

impl Kept {
  fn read(database: Arc<Database>, table: String) -> Result<Self, redb::Error> {
    let mut items = BTreeMap::new();
    let rows: TableDefinition<'_, &str, &str> = TableDefinition::new(&table);
    match database.begin_read()?.open_table(rows) {
      Ok(rows) => {
        for row in rows.iter()? {
          let (key, value) = row?;
          items.insert(key.value().to_owned(), value.value().to_owned());
        }
      }
      Err(TableError::TableDoesNotExist(_)) => {}
      Err(error) => return Err(error.into()),
    }
    Ok(Self {
      bytes: items.iter().map(|(key, value)| key.len() + value.len()).sum(),
      database,
      table,
      items,
      changed: BTreeSet::new(),
      saved: None,
    })
  }

  /// Whether there was room for it.
  fn set(&mut self, key: String, value: String) -> bool {
    let old = self.items.get(&key);
    if old == Some(&value) {
      return true;
    }
    let before = old.map_or(0, |old| key.len() + old.len());
    let bytes = self.bytes - before + key.len() + value.len();
    if bytes > LIMIT {
      return false;
    }
    self.items.insert(key.clone(), value);
    self.changed.insert(key);
    self.bytes = bytes;
    true
  }

  fn remove(&mut self, key: String) {
    if let Some(value) = self.items.remove(&key) {
      self.bytes -= key.len() + value.len();
      self.changed.insert(key);
    }
  }

  fn clear(&mut self) {
    self.changed.extend(std::mem::take(&mut self.items).into_keys());
    self.bytes = 0;
  }

  /// Saves what has changed, unless something was saved less than a second before `now`.
  fn keep(&mut self, now: Instant) -> Result<(), redb::Error> {
    let lately = |saved| now.saturating_duration_since(saved) < SAVE_EVERY;
    if self.changed.is_empty() || self.saved.is_some_and(lately) {
      return Ok(());
    }
    // Before the saving, so that one that fails is tried again in a second and not in every tick.
    self.saved = Some(now);
    self.save()
  }

  /// One transaction for all that changed: the database has all of it or none. Nothing kept is no table.
  fn save(&mut self) -> Result<(), redb::Error> {
    if self.changed.is_empty() {
      return Ok(());
    }
    let rows: TableDefinition<'_, &str, &str> = TableDefinition::new(&self.table);
    let write = self.database.begin_write()?;
    if self.items.is_empty() {
      write.delete_table(rows)?;
    } else {
      let mut rows = write.open_table(rows)?;
      for key in &self.changed {
        match self.items.get(key) {
          Some(value) => rows.insert(key.as_str(), value.as_str())?,
          None => rows.remove(key.as_str())?,
        };
      }
    }
    write.commit()?;
    self.changed.clear();
    Ok(())
  }
}

impl Drop for Kept {
  fn drop(&mut self) {
    if let Err(error) = self.save() {
      let script = &self.table;
      error!(target: "script", %script, %error, "what it kept in localStorage since the last saving is lost");
    }
  }
}

/// One engine's `localStorage`. Its table is opened when the script first asks: the folders are not known before
/// the scripts are run.
#[derive(Clone)]
pub struct Storage(Arc<Shelf>);

struct Shelf {
  table: String,
  registry: Weak<Registry>,
  kept: Mutex<Option<Arc<Mutex<Kept>>>>,
}

impl Storage {
  /// The storage of the script `name`, or with `of_runs` that of code run on request.
  pub fn new(name: &str, of_runs: bool, registry: Weak<Registry>) -> Self {
    Self(Arc::new(Shelf {
      table: if of_runs { OF_RUNS } else { name }.to_owned(),
      registry,
      kept: Mutex::new(None),
    }))
  }

  fn kept(&self) -> Result<Arc<Mutex<Kept>>, StorageError> {
    let mut kept = self.0.kept.lock();
    if let Some(kept) = &*kept {
      return Ok(kept.clone());
    }
    let registry = self.0.registry.upgrade();
    let file = registry.and_then(|registry| registry.storage_file());
    let opened = open(file.ok_or(StorageError::NoFolder)?, &self.0.table)?;
    *kept = Some(opened.clone());
    Ok(opened)
  }

  /// Saves what the script has changed, a second at least after the last time.
  pub fn keep(&self, now: Instant) -> Result<(), Box<redb::Error>> {
    match &*self.0.kept.lock() {
      Some(kept) => kept.lock().keep(now).map_err(Box::new),
      None => Ok(()),
    }
  }

  fn with<R>(&self, ctx: &Ctx<'_>, work: impl FnOnce(&mut Kept) -> R) -> rquickjs::Result<R> {
    match self.kept() {
      Ok(kept) => Ok(work(&mut kept.lock())),
      Err(error) => Err(Exception::throw_message(ctx, &error.to_string())),
    }
  }
}

pub fn install(ctx: &Ctx<'_>, storage: &Storage) -> rquickjs::Result<()> {
  let kept = Object::new(ctx.clone())?;
  kept.set("limit", LIMIT as f64)?;
  let mine = storage.clone();
  let length = move |ctx: Ctx<'_>| mine.with(&ctx, |kept| kept.items.len());
  kept.set("length", Function::new(ctx.clone(), length)?)?;
  let mine = storage.clone();
  let key = move |ctx: Ctx<'_>, index: f64| mine.with(&ctx, |kept| kept.items.keys().nth(index as usize).cloned());
  kept.set("key", Function::new(ctx.clone(), key)?)?;
  let mine = storage.clone();
  let get = move |ctx: Ctx<'_>, key: String| mine.with(&ctx, |kept| kept.items.get(&key).cloned());
  kept.set("get", Function::new(ctx.clone(), get)?)?;
  let mine = storage.clone();
  let set = move |ctx: Ctx<'_>, key: String, value: String| mine.with(&ctx, |kept| kept.set(key, value));
  kept.set("set", Function::new(ctx.clone(), set)?)?;
  let mine = storage.clone();
  let remove = move |ctx: Ctx<'_>, key: String| mine.with(&ctx, |kept| kept.remove(key));
  kept.set("remove", Function::new(ctx.clone(), remove)?)?;
  let mine = storage.clone();
  let clear = move |ctx: Ctx<'_>| mine.with(&ctx, Kept::clear);
  kept.set("clear", Function::new(ctx.clone(), clear)?)?;
  ctx.eval::<Function<'_>, _>(SOURCE)?.call((kept,))
}
