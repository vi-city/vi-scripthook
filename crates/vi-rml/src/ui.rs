//! RmlUi with its documents, and what it draws on: a window, or a picture kept in memory.
//!
//! A process has one [`Ui`] at a time, since RmlUi keeps its state in the process, and a `Ui` stays on the thread
//! that made it. What RmlUi itself has to say (a style it does not know, a file it cannot open) goes to `tracing`
//! under the target `rmlui`.
#![allow(unsafe_code)] // calls into the C++ layer (`cpp/vi_rml.h`)

use std::{
  ffi::{c_char, c_void},
  fmt,
  path::{Path, PathBuf},
  ptr::{self, NonNull},
  slice,
  time::Duration,
};

use tracing::{debug, error, info, trace, warn};

use crate::{ffi, window::WindowHandle};

/// In pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
  pub width: u32,
  pub height: u32,
}

/// What draws the frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Device {
  /// The graphics card, or the processor where there is none.
  Hardware,
  /// The processor (Windows' WARP): the same picture on every machine.
  Software,
}

/// A loaded document, until it is closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Document(u32);

#[derive(Debug)]
pub enum Error {
  /// The process has a `Ui` already.
  Busy,
  /// DirectX refused, with this `HRESULT`.
  Graphics { doing: &'static str, hresult: i32 },
  /// RmlUi refused: why is in the log.
  Refused { doing: &'static str },
  /// The document is closed, or has no element of that id.
  NotFound,
  /// A side of zero pixels, or of more than DirectX takes.
  Size(Size),
  /// RmlUi takes its paths as UTF-8, which this one is not.
  Path(PathBuf),
  /// Only a `Ui` without a window keeps its picture.
  NoPicture,
  /// No frame was drawn: the frames before it are still on their way to the screen. The next try may do.
  NotYet,
}

impl fmt::Display for Error {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Busy => f.write_str("the process has a Ui already"),
      // An HRESULT is read as hexadecimal: 0x887A0005, not -2005270523.
      Self::Graphics { doing, hresult } => write!(f, "{doing}: DirectX refused with {:#010X}", hresult.cast_unsigned()),
      Self::Refused { doing } => write!(f, "{doing}: RmlUi refused; its log says why"),
      Self::NotFound => f.write_str("no such document, or no element of that id in it"),
      Self::Size(size) => write!(f, "{} by {} pixels is no size to draw at", size.width, size.height),
      Self::Path(path) => write!(f, "{} is not UTF-8", path.display()),
      Self::NoPicture => f.write_str("a Ui shown in a window keeps no picture to read"),
      Self::NotYet => f.write_str("no frame was drawn: the frames before it are still on their way to the screen"),
    }
  }
}

impl std::error::Error for Error {}

/// The DirectX texture size limit: no surface is larger.
const LARGEST_SIDE: u32 = 16_384;

pub struct Ui {
  raw: NonNull<ffi::ViRml>,
  size: Size,
  keeps_picture: bool,
}

/// Where a `Ui`'s frames go.
enum Target {
  Memory,
  Window(WindowHandle),
  Frames { frames: NonNull<ffi::Frames>, adapter: i64 },
}

impl Ui {
  /// A `Ui` whose frames are kept in memory, to be read with [`Ui::pixels`].
  pub fn in_memory(size: Size, device: Device) -> Result<Self, Error> {
    Self::create(&Target::Memory, size, device)
  }

  /// A `Ui` whose frames are shown in `window`, with what is behind the window showing through wherever no element
  /// is. The window is one made for it (`WS_EX_NOREDIRECTIONBITMAP`), as [`crate::Overlay`] makes.
  pub fn in_window(window: WindowHandle, size: Size) -> Result<Self, Error> {
    Self::create(&Target::Window(window), size, Device::Hardware)
  }

  /// A `Ui` whose frames go to `frames`, to be laid over the frames of the program that draws with the graphics
  /// card `adapter` (its LUID). `frames` outlives the `Ui`.
  pub(crate) fn in_frames(frames: NonNull<ffi::Frames>, adapter: i64, size: Size) -> Result<Self, Error> {
    Self::create(&Target::Frames { frames, adapter }, size, Device::Hardware)
  }

  fn create(target: &Target, size: Size, device: Device) -> Result<Self, Error> {
    let (width, height) = sides(size)?;
    let (window, frames, adapter) = match *target {
      Target::Memory => (ptr::null_mut(), ptr::null_mut(), 0),
      Target::Window(window) => (window.as_ptr(), ptr::null_mut(), 0),
      Target::Frames { frames, adapter } => (ptr::null_mut(), frames.as_ptr(), adapter),
    };
    let options = ffi::Options {
      width,
      height,
      window,
      software: i32::from(device == Device::Software),
      frames,
      adapter,
      log: Some(log),
      log_user: ptr::null_mut(),
    };
    let mut raw = ptr::null_mut();
    let mut hresult = 0;
    // SAFETY: the three pointers are to values that live for the call, as the function asks.
    let status = unsafe { ffi::vi_rml_create(&raw const options, &raw mut raw, &raw mut hresult) };
    check(status, "starting", hresult)?;
    let raw = NonNull::new(raw).ok_or(Error::Refused { doing: "starting" })?;
    Ok(Self {
      raw,
      size,
      keeps_picture: matches!(target, Target::Memory),
    })
  }

  pub fn size(&self) -> Size {
    self.size
  }

  /// Draws at another size from the next frame on.
  pub fn resize(&mut self, size: Size) -> Result<(), Error> {
    let (width, height) = sides(size)?;
    let mut hresult = 0;
    // SAFETY: `raw` is the live instance, on its own thread; `hresult` lives for the call.
    let status = unsafe { ffi::vi_rml_resize(self.raw.as_ptr(), width, height, &raw mut hresult) };
    check(status, "resizing", hresult)?;
    self.size = size;
    Ok(())
  }

  /// A font file (`.ttf`, `.otf`), whose family the style sheets then name. A fallback font gives the characters
  /// another font lacks. The file is the caller's own choice: `confine` does not hold it back.
  pub fn load_font(&mut self, path: &Path, fallback: bool) -> Result<(), Error> {
    let path = utf8(path)?;
    // SAFETY: `raw` is the live instance; the text is given with its length and read during the call.
    let status = unsafe { ffi::vi_rml_load_font(self.raw.as_ptr(), text(path), path.len(), i32::from(fallback)) };
    check(status, "loading a font", 0)
  }

  /// From now on a document, and whatever it names (style sheets, images, templates), is read only from under
  /// these folders, with every `..`, link and junction followed first. With no folder, no file is read. Until
  /// this is called any file is: a program that shows documents of its own needs no more.
  pub fn confine(&mut self, roots: &[PathBuf]) -> Result<(), Error> {
    let lines: Vec<&str> = roots.iter().map(|root| utf8(root)).collect::<Result<_, _>>()?;
    let lines = lines.join("\n");
    // SAFETY: as in `load_font`.
    let status = unsafe { ffi::vi_rml_confine(self.raw.as_ptr(), text(&lines), lines.len()) };
    check(status, "confining the documents", 0)
  }

  /// Loads the document of an `.rml` file and shows it.
  pub fn load_document(&mut self, path: &Path) -> Result<Document, Error> {
    let path = utf8(path)?;
    let mut document = 0;
    // SAFETY: as in `load_font`; `document` lives for the call.
    let status = unsafe { ffi::vi_rml_load_document(self.raw.as_ptr(), text(path), path.len(), &raw mut document) };
    check(status, "loading a document", 0)?;
    Ok(Document(document))
  }

  /// Loads a document from its text and shows it. `url` is where the text is taken to come from: the style
  /// sheets and images it names are looked for beside it.
  pub fn load_document_text(&mut self, rml: &str, url: &str) -> Result<Document, Error> {
    let mut document = 0;
    // SAFETY: as in `load_font`; `document` lives for the call.
    let status = unsafe {
      ffi::vi_rml_load_document_text(
        self.raw.as_ptr(),
        text(rml),
        rml.len(),
        text(url),
        url.len(),
        &raw mut document,
      )
    };
    check(status, "loading a document", 0)?;
    Ok(Document(document))
  }

  pub fn close_document(&mut self, document: Document) -> Result<(), Error> {
    // SAFETY: `raw` is the live instance, on its own thread.
    let status = unsafe { ffi::vi_rml_close_document(self.raw.as_ptr(), document.0) };
    check(status, "closing a document", 0)
  }

  pub fn show_document(&mut self, document: Document, visible: bool) -> Result<(), Error> {
    // SAFETY: `raw` is the live instance, on its own thread.
    let status = unsafe { ffi::vi_rml_show_document(self.raw.as_ptr(), document.0, i32::from(visible)) };
    check(status, "showing a document", 0)
  }

  /// Replaces what is inside the element of this id with `rml`.
  pub fn set_inner_rml(&mut self, document: Document, id: &str, rml: &str) -> Result<(), Error> {
    // SAFETY: as in `load_font`.
    let status =
      unsafe { ffi::vi_rml_set_inner_rml(self.raw.as_ptr(), document.0, text(id), id.len(), text(rml), rml.len()) };
    check(status, "changing an element", 0)
  }

  /// Gives the element of this id the class `name`, or takes it away.
  pub fn set_class(&mut self, document: Document, id: &str, name: &str, on: bool) -> Result<(), Error> {
    // SAFETY: as in `load_font`.
    let status = unsafe {
      ffi::vi_rml_set_class(
        self.raw.as_ptr(),
        document.0,
        text(id),
        id.len(),
        text(name),
        name.len(),
        i32::from(on),
      )
    };
    check(status, "changing an element", 0)
  }

  /// Sets one property of the element's own style, written as a style sheet writes it: `left` and `120px`.
  /// [`Error::Refused`] for a property RmlUi does not know, or a value it cannot read.
  pub fn set_property(&mut self, document: Document, id: &str, name: &str, value: &str) -> Result<(), Error> {
    // SAFETY: as in `load_font`.
    let status = unsafe {
      ffi::vi_rml_set_property(
        self.raw.as_ptr(),
        document.0,
        text(id),
        id.len(),
        text(name),
        name.len(),
        text(value),
        value.len(),
      )
    };
    check(status, "changing an element's style", 0)
  }

  /// Lays out and draws a frame, and shows it in the window if there is one, which waits for the screen's next
  /// refresh. Returns how long the picture stays true with nothing else changing: zero while something moves,
  /// `None` at rest.
  pub fn render(&mut self) -> Result<Option<Duration>, Error> {
    let mut next_update = 0.0;
    let mut hresult = 0;
    // SAFETY: `raw` is the live instance, on its own thread; both values live for the call.
    let status = unsafe { ffi::vi_rml_render(self.raw.as_ptr(), &raw mut next_update, &raw mut hresult) };
    check(status, "drawing a frame", hresult)?;
    // Infinite at rest, which no `Duration` is.
    Ok(Duration::try_from_secs_f64(next_update).ok())
  }

  /// The last frame: four bytes a pixel (red, green, blue, alpha), rows from the top, the colours already
  /// multiplied by the alpha.
  pub fn pixels(&mut self) -> Result<Vec<u8>, Error> {
    if !self.keeps_picture {
      return Err(Error::NoPicture);
    }
    let mut pixels = vec![0u8; self.size.width as usize * self.size.height as usize * 4];
    let mut hresult = 0;
    // SAFETY: `raw` is the live instance; the buffer is as long as said, and written during the call only.
    let status =
      unsafe { ffi::vi_rml_read_pixels(self.raw.as_ptr(), pixels.as_mut_ptr(), pixels.len(), &raw mut hresult) };
    check(status, "reading a frame", hresult)?;
    Ok(pixels)
  }
}

impl Drop for Ui {
  fn drop(&mut self) {
    // SAFETY: `raw` is the live instance, never used again.
    unsafe { ffi::vi_rml_destroy(self.raw.as_ptr()) };
  }
}

fn sides(size: Size) -> Result<(i32, i32), Error> {
  let side = |pixels: u32| {
    (1..=LARGEST_SIDE)
      .contains(&pixels)
      .then(|| i32::try_from(pixels).ok())
      .flatten()
      .ok_or(Error::Size(size))
  };
  Ok((side(size.width)?, side(size.height)?))
}

fn utf8(path: &Path) -> Result<&str, Error> {
  path.to_str().ok_or_else(|| Error::Path(path.to_path_buf()))
}

fn text(text: &str) -> *const c_char {
  text.as_ptr().cast()
}

fn check(status: i32, doing: &'static str, hresult: i32) -> Result<(), Error> {
  match status {
    ffi::OK => Ok(()),
    ffi::BUSY => Err(Error::Busy),
    ffi::GRAPHICS => Err(Error::Graphics { doing, hresult }),
    ffi::NOT_FOUND => Err(Error::NotFound),
    ffi::LATER => Err(Error::NotYet),
    // `REFUSED`, and an argument the layer would not take, which the checks here leave no way to give.
    _ => Err(Error::Refused { doing }),
  }
}

/// RmlUi's messages, by its own levels (`Rml::Log::Type`).
#[expect(
  clippy::cognitive_complexity,
  reason = "five lines of logging, each a macro that counts for many branches"
)]
extern "C" fn log(_user: *mut c_void, level: i32, message: *const c_char, length: usize) {
  if message.is_null() {
    return;
  }
  // SAFETY: the layer gives `length` bytes that live for this call.
  let bytes = unsafe { slice::from_raw_parts(message.cast::<u8>(), length) };
  let message = String::from_utf8_lossy(bytes);
  match level {
    1 | 2 => error!(target: "rmlui", "{message}"),
    3 => warn!(target: "rmlui", "{message}"),
    0 => info!(target: "rmlui", "{message}"),
    4 => debug!(target: "rmlui", "{message}"),
    _ => trace!(target: "rmlui", "{message}"),
  }
}
