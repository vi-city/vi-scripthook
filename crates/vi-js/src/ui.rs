//! `ui`: documents of RML and RCSS (RmlUi's HTML and CSS) shown in the game's picture. A script loads a document
//! from a file of its own folder and changes its elements by their ids; the host lays the documents out and draws
//! them. A script also brings the fonts its documents name, as files of its folder.
//!
//! A script reads nothing of the machine but its own folder: a file is named by a path from that folder, and one
//! that leads out of it is refused (`named`). Code run on request has the folder the host gives it for that. What
//! a document names in its turn is held to the scripts' folders by the host, which is told them (`folders_are`).
//!
//! What a script asks goes to the host and is done there before the next frame is drawn. Nothing here waits for
//! it, so what fails there (a file that is no document, an id no element has) is said in the log and not thrown.
//!
//! A document has an owner, as a timer has (`timers`): the run of code on request that loaded it, in the engine
//! where the runs are many. Stopping a run closes its documents, and an open document keeps its run from being over
//! (`eval`).

use std::{
  fmt, fs,
  path::{Component, Path, PathBuf},
  sync::{
    Arc, OnceLock,
    atomic::{AtomicU32, Ordering},
  },
};

use parking_lot::Mutex;
use rquickjs::{Ctx, Exception, Function, Object, object::Property};

/// What draws the documents. A document is known by the number the script was given for it.
pub struct Host {
  /// Loads the document of this file and shows it.
  pub load: fn(document: u32, file: &Path),
  pub close: fn(document: u32),
  pub show: fn(document: u32, visible: bool),
  /// Replaces what is inside the element of this id.
  pub set_content: fn(document: u32, id: &str, rml: &str),
  pub set_class: fn(document: u32, id: &str, class: &str, on: bool),
  /// Sets one property of the element's own style, as a style sheet writes it.
  pub set_style: fn(document: u32, id: &str, property: &str, value: &str),
  /// Makes the font of this file known to every document, by the family the file itself names.
  pub load_font: fn(file: &Path),
  /// Told the folders the scripts are taken from, each time they are read: what a document names is read under
  /// them and nowhere else. It answers with the folder code run on request names its files in, which is read
  /// too, or with none.
  pub folders: fn(scripts: &[PathBuf]) -> Option<PathBuf>,
}

static HOST: OnceLock<Host> = OnceLock::new();
/// The folder code run on request names its files in.
static OF_RUNS: Mutex<Option<PathBuf>> = Mutex::new(None);
static LAST_DOCUMENT: AtomicU32 = AtomicU32::new(0);

#[derive(Debug, PartialEq, Eq)]
pub struct HostAlreadySet;

impl fmt::Display for HostAlreadySet {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("the documents have what draws them already")
  }
}

impl std::error::Error for HostAlreadySet {}

/// Gives the scripts their documents. The host does this once; without it `ui` throws.
pub fn set_host(host: Host) -> Result<(), HostAlreadySet> {
  HOST.set(host).map_err(|_| HostAlreadySet)
}

/// Tells what draws the documents the folders the scripts are taken from.
pub(crate) fn folders_are(scripts: &[PathBuf]) {
  if let Some(host) = HOST.get() {
    *OF_RUNS.lock() = (host.folders)(scripts);
  }
}

/// An open document, and the owner that loaded it.
type Open = Arc<Mutex<Vec<(u32, u32)>>>;

/// The documents one script has open: closed when the script's engine is dropped.
pub struct Documents(Open);

impl Drop for Documents {
  fn drop(&mut self) {
    close_where(&self.0, |_| true);
  }
}

fn close_where(open: &Mutex<Vec<(u32, u32)>>, whose: impl Fn(u32) -> bool) {
  let closed: Vec<u32> = {
    let mut open = open.lock();
    let closed = open
      .iter()
      .filter(|(_, owner)| whose(*owner))
      .map(|(document, _)| *document);
    let closed = closed.collect();
    open.retain(|(_, owner)| !whose(*owner));
    closed
  };
  if let Some(host) = HOST.get() {
    closed.into_iter().for_each(host.close);
  }
}

/// Whose what is asked for now is: the run of code on request that is running, zero in a script's own engine.
fn owner(ctx: &Ctx<'_>) -> rquickjs::Result<u32> {
  ctx.globals().get::<_, Function<'_>>("__viOwner")?.call(())
}

fn host<'a>(ctx: &Ctx<'_>) -> rquickjs::Result<&'a Host> {
  HOST
    .get()
    .ok_or_else(|| Exception::throw_message(ctx, "ui: nothing draws documents here"))
}

/// The host, for a document that is this script's.
fn owned<'a>(ctx: &Ctx<'_>, open: &Mutex<Vec<(u32, u32)>>, document: u32) -> rquickjs::Result<&'a Host> {
  let host = host(ctx)?;
  if open.lock().iter().any(|(open, _)| *open == document) {
    Ok(host)
  } else {
    let why = format!("ui: {document} is no document this script has open");
    Err(Exception::throw_message(ctx, &why))
  }
}

/// The folder whose files what runs here may name: the script's own, or the one code run on request is given. A
/// script that is one file has none.
fn home(ctx: &Ctx<'_>, folder: Option<&Path>) -> rquickjs::Result<PathBuf> {
  if let Some(folder) = folder {
    return Ok(folder.to_path_buf());
  }
  if owner(ctx)? == 0 {
    let why = "ui: a script that is one file has no files of its own: make it a folder with a main.js";
    return Err(Exception::throw_message(ctx, why));
  }
  let why = "ui: code run on request has no folder here to name its files in";
  OF_RUNS.lock().clone().ok_or_else(|| Exception::throw_message(ctx, why))
}

/// The file a script names, by a path from its folder (`home`). It throws for a path that leads out of that
/// folder, and for a file that is not there. What is outside is refused in the same words whether it is there or
/// not: a full path and one with `..` with no look at the disk, one that leaves by a link or a junction once it
/// is followed.
fn named(ctx: &Ctx<'_>, folder: Option<&Path>, name: &str) -> rquickjs::Result<PathBuf> {
  let home = home(ctx, folder)?;
  let outside = || {
    let why = format!("ui: \"{name}\" is no path inside the folder of what asks: no full path, and no ..");
    Exception::throw_message(ctx, &why)
  };
  let within = |part| matches!(part, Component::Normal(_) | Component::CurDir);
  if !Path::new(name).components().all(within) {
    return Err(outside());
  }
  let file = home.join(name);
  if !file.is_file() {
    let why = format!("ui: there is no file {}", file.display());
    return Err(Exception::throw_message(ctx, &why));
  }
  match (fs::canonicalize(&file), fs::canonicalize(&home)) {
    (Ok(real), Ok(home)) if real.starts_with(&home) => Ok(file),
    _ => Err(outside()),
  }
}

/// `folder` is the script's own, where its documents and fonts are; a script that has none has no files.
pub fn install(ctx: &Ctx<'_>, folder: Option<PathBuf>) -> rquickjs::Result<Documents> {
  let open: Open = Arc::new(Mutex::new(Vec::new()));
  let ui = Object::new(ctx.clone())?;

  // For `eval`: how many documents an owner has open, and the closing of them all.
  let mine = open.clone();
  let count = Function::new(ctx.clone(), move |owner: u32| {
    mine.lock().iter().filter(|(_, of)| *of == owner).count()
  })?;
  ctx.globals().prop("__viDocuments", Property::from(count))?;
  let mine = open.clone();
  let close = Function::new(ctx.clone(), move |owner: u32| close_where(&mine, |of| of == owner))?;
  ctx.globals().prop("__viCloseDocuments", Property::from(close))?;

  let (mine, own) = (open.clone(), folder.clone());
  ui.set(
    "load",
    Function::new(ctx.clone(), move |ctx: Ctx<'_>, name: String| {
      let host = host(&ctx)?;
      let file = named(&ctx, own.as_deref(), &name)?;
      let document = LAST_DOCUMENT.fetch_add(1, Ordering::Relaxed) + 1;
      mine.lock().push((document, owner(&ctx)?));
      (host.load)(document, &file);
      Ok::<u32, rquickjs::Error>(document)
    })?,
  )?;

  ui.set(
    "loadFont",
    Function::new(ctx.clone(), move |ctx: Ctx<'_>, name: String| {
      (host(&ctx)?.load_font)(&named(&ctx, folder.as_deref(), &name)?);
      Ok::<(), rquickjs::Error>(())
    })?,
  )?;

  let mine = open.clone();
  ui.set(
    "close",
    Function::new(ctx.clone(), move |ctx: Ctx<'_>, document: u32| {
      let host = owned(&ctx, &mine, document)?;
      mine.lock().retain(|(open, _)| *open != document);
      (host.close)(document);
      Ok::<(), rquickjs::Error>(())
    })?,
  )?;

  let mine = open.clone();
  ui.set(
    "show",
    Function::new(ctx.clone(), move |ctx: Ctx<'_>, document: u32, visible: bool| {
      (owned(&ctx, &mine, document)?.show)(document, visible);
      Ok::<(), rquickjs::Error>(())
    })?,
  )?;

  install_changes(ctx, &ui, &open)?;

  ctx.globals().set("ui", ui)?;
  Ok(Documents(open))
}

/// The functions that change an element of a document by its id.
fn install_changes<'js>(ctx: &Ctx<'js>, ui: &Object<'js>, open: &Open) -> rquickjs::Result<()> {
  let mine = open.clone();
  ui.set(
    "setContent",
    Function::new(
      ctx.clone(),
      move |ctx: Ctx<'_>, document: u32, id: String, rml: String| {
        (owned(&ctx, &mine, document)?.set_content)(document, &id, &rml);
        Ok::<(), rquickjs::Error>(())
      },
    )?,
  )?;

  let mine = open.clone();
  ui.set(
    "setClass",
    Function::new(
      ctx.clone(),
      move |ctx: Ctx<'_>, document: u32, id: String, class: String, on: bool| {
        (owned(&ctx, &mine, document)?.set_class)(document, &id, &class, on);
        Ok::<(), rquickjs::Error>(())
      },
    )?,
  )?;

  let mine = open.clone();
  ui.set(
    "setStyle",
    Function::new(
      ctx.clone(),
      move |ctx: Ctx<'_>, document: u32, id: String, property: String, value: String| {
        (owned(&ctx, &mine, document)?.set_style)(document, &id, &property, &value);
        Ok::<(), rquickjs::Error>(())
      },
    )?,
  )?;
  Ok(())
}
