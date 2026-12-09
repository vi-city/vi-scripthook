//! Shows the demo document over a window of another program, such as a game: the check that an overlay is seen
//! there, lets what is behind it show, and what it costs.
//!
//! `cargo run --release --example overlay -- <part of the window's title | the process's number> [--still]`
//!
//! The document shows while that window is in front. `--still` stops the dot's pulsing, so that no frame is drawn
//! but once a second, for the clock. Ctrl+C ends it; so does closing the window.
#![allow(clippy::print_stdout, clippy::print_stderr)] // a program for the terminal

use std::{
  env,
  error::Error,
  path::{Path, PathBuf},
  process::ExitCode,
  thread,
  time::{Duration, Instant},
};

use vi_rml::{Document, Overlay, OverlayError, Ui, WindowHandle};

fn main() -> ExitCode {
  tracing_subscriber::fmt().with_writer(std::io::stderr).init();
  let arguments: Vec<String> = env::args().skip(1).collect();
  let still = arguments.iter().any(|argument| argument == "--still");
  let Some(which) = arguments.iter().find(|argument| !argument.starts_with("--")) else {
    eprintln!("usage: overlay <part of the window's title | the process's number> [--still]");
    return ExitCode::FAILURE;
  };
  match show(which, still) {
    Ok(()) => ExitCode::SUCCESS,
    Err(error) => {
      eprintln!("overlay: {error}");
      ExitCode::FAILURE
    }
  }
}

fn show(which: &str, still: bool) -> Result<(), Box<dyn Error>> {
  let target = match which.parse::<u32>() {
    Ok(process) => WindowHandle::of_process(process),
    Err(_) => WindowHandle::titled(which),
  }
  .ok_or_else(|| format!("no window on the screen for \"{which}\""))?;

  let overlay = Overlay::over(target)?;
  let document = overlay.with(move |ui| load(ui, still))??;
  println!("the document shows while that window is in front; Ctrl+C ends this");

  let began = Instant::now();
  loop {
    let seconds = began.elapsed().as_secs();
    let clock = format!("running for {}:{:02}", seconds / 60, seconds % 60);
    match overlay.with(move |ui| ui.set_inner_rml(document, "clock", &clock)) {
      Ok(changed) => changed?,
      Err(OverlayError::Stopped) => {
        println!("the window is gone");
        return Ok(());
      }
      Err(error) => return Err(error.into()),
    }
    thread::sleep(Duration::from_secs(1));
  }
}

fn load(ui: &mut Ui, still: bool) -> Result<Document, vi_rml::Error> {
  let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/demo");
  let fonts = PathBuf::from(env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into())).join("Fonts");
  ui.load_font(&fonts.join("segoeui.ttf"), true)?;
  ui.load_font(&fonts.join("segoeuib.ttf"), false)?;
  let document = ui.load_document(&demo.join("menu.rml"))?;
  ui.set_class(document, "dot", "still", still)?;
  Ok(document)
}
