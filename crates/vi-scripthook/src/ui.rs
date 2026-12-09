//! The scripts' documents (`vi_js::ui`), drawn by vi-rml into the frames the game presents.
//!
//! What a script asks is sent to vi-rml's own thread and done there. The tick never waits for it: the thread that
//! presents the game's frames may be waiting for the tick.
//!
//! What the scripts ask in one tick is sent as one piece when the tick ends (`flush`), so a frame is drawn with all
//! of it or none: an element moved by two properties is not shown with one of them.
//!
//! A document reads nothing of the machine but the folders the scripts are taken from and the one of the snippets
//! (`folders`): the style sheets, images and templates it names are held to them by vi-rml. Until the folders
//! are known no file is read at all.

use std::{
  collections::{HashMap, HashSet},
  env,
  path::{Path, PathBuf},
  sync::OnceLock,
};

use parking_lot::Mutex;
use tracing::{error, warn};
use vi_rml::{Document, InFrame, Ui};

/// Windows' own fonts, which a document names as the family "Segoe UI": the regular one, which also gives the
/// characters another font lacks, and the bold.
const FONTS: [(&str, bool); 2] = [("segoeui.ttf", true), ("segoeuib.ttf", false)];

type Work = Box<dyn FnOnce(&Drawn, &mut Ui) + Send>;

struct Drawn {
  frames: InFrame,
  /// The documents by the numbers the scripts know them by. Touched on vi-rml's thread alone.
  documents: Mutex<HashMap<u32, Document>>,
  /// What the scripts asked since the last tick ended. Only the tick adds to it and takes it, one tick at a time.
  asked: Mutex<Vec<Work>>,
  /// The files the scripts' fonts were loaded from. Touched on vi-rml's thread alone.
  fonts: Mutex<HashSet<PathBuf>>,
}

static DRAWN: OnceLock<Drawn> = OnceLock::new();

/// Hooks the game's frames and gives the scripts their documents. Without it `ui` throws in a script.
pub fn start() {
  let frames = match InFrame::install() {
    Ok(frames) => frames,
    Err(error) => {
      error!(%error, "the scripts have no documents: the game's frames are not hooked");
      return;
    }
  };
  frames.send(load_fonts);
  let drawn = Drawn {
    frames,
    documents: Mutex::new(HashMap::new()),
    asked: Mutex::new(Vec::new()),
    fonts: Mutex::new(HashSet::new()),
  };
  if DRAWN.set(drawn).is_err() {
    return;
  }
  let host = vi_js::ui::Host {
    load,
    close,
    show,
    set_content,
    set_class,
    set_style,
    load_font,
    folders,
  };
  if let Err(error) = vi_js::ui::set_host(host) {
    warn!(%error, "the scripts' documents are drawn as before");
  }
}

fn load_fonts(ui: &mut Ui) {
  if let Err(error) = ui.confine(&[]) {
    error!(%error, "ui: the documents are not held to the scripts' folders");
  }
  let fonts = PathBuf::from(env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into())).join("Fonts");
  for (file, fallback) in FONTS {
    if let Err(error) = ui.load_font(&fonts.join(file), fallback) {
      warn!(%error, file, "a font of Windows' was not loaded: documents that name it show no text");
    }
  }
}

fn send(work: impl FnOnce(&Drawn, &mut Ui) + Send + 'static) {
  if let Some(drawn) = DRAWN.get() {
    drawn.asked.lock().push(Box::new(work));
  }
}

/// Sends what the scripts asked in the tick that ends, to be done together before the next frame is drawn.
pub fn flush() {
  let Some(drawn) = DRAWN.get() else { return };
  let asked = std::mem::take(&mut *drawn.asked.lock());
  if !asked.is_empty() {
    drawn
      .frames
      .send(move |ui| asked.into_iter().for_each(|work| work(drawn, ui)));
  }
}

/// Does `work` with a document a script loaded, and says in the log what did not work.
fn with(
  number: u32,
  doing: &'static str,
  work: impl FnOnce(&mut Ui, Document) -> Result<(), vi_rml::Error> + Send + 'static,
) {
  send(move |drawn, ui| {
    let Some(document) = drawn.documents.lock().get(&number).copied() else {
      warn!(document = number, "ui: {doing}: the document was not loaded");
      return;
    };
    if let Err(error) = work(ui, document) {
      warn!(document = number, %error, "ui: {doing}");
    }
  });
}

/// Lets the documents read under the folders the scripts are taken from and under the one of the snippets, which
/// is where code run on request names its files, and nowhere else.
fn folders(scripts: &[PathBuf]) -> Option<PathBuf> {
  let snippets = scripts.first().and_then(|first| vi_link::snippets_dir(first));
  let read: Vec<PathBuf> = scripts.iter().chain(&snippets).cloned().collect();
  send(move |_, ui| {
    if let Err(error) = ui.confine(&read) {
      error!(%error, "ui: the documents are not held to the scripts' folders");
    }
  });
  snippets
}

/// A font stays for as long as the game runs: RmlUi has no way to let one go, and a script loaded again asks for
/// its fonts again, so a file is loaded the first time only.
fn load_font(file: &Path) {
  let file = file.to_path_buf();
  send(move |drawn, ui| {
    if drawn.fonts.lock().contains(&file) {
      return;
    }
    match ui.load_font(&file, false) {
      Ok(()) => {
        drawn.fonts.lock().insert(file);
      }
      Err(error) => warn!(file = %file.display(), %error, "ui: loading a font"),
    }
  });
}

fn load(number: u32, file: &Path) {
  let file = file.to_path_buf();
  send(move |drawn, ui| match ui.load_document(&file) {
    Ok(document) => {
      drawn.documents.lock().insert(number, document);
    }
    Err(error) => warn!(document = number, file = %file.display(), %error, "ui: loading a document"),
  });
}

fn close(number: u32) {
  send(move |drawn, ui| {
    // None for a document that did not load: there is nothing to close.
    if let Some(document) = drawn.documents.lock().remove(&number)
      && let Err(error) = ui.close_document(document)
    {
      warn!(document = number, %error, "ui: closing a document");
    }
  });
}

fn show(number: u32, visible: bool) {
  with(number, "showing a document", move |ui, document| {
    ui.show_document(document, visible)
  });
}

fn set_content(number: u32, id: &str, rml: &str) {
  let (id, rml) = (id.to_owned(), rml.to_owned());
  with(number, "changing what an element holds", move |ui, document| {
    ui.set_inner_rml(document, &id, &rml)
  });
}

fn set_class(number: u32, id: &str, class: &str, on: bool) {
  let (id, class) = (id.to_owned(), class.to_owned());
  with(number, "changing an element's class", move |ui, document| {
    ui.set_class(document, &id, &class, on)
  });
}

fn set_style(number: u32, id: &str, property: &str, value: &str) {
  let (id, property, value) = (id.to_owned(), property.to_owned(), value.to_owned());
  with(number, "changing an element's style", move |ui, document| {
    ui.set_property(document, &id, &property, &value)
  });
}
