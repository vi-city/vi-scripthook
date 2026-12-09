//! Draws a document into memory and writes the picture as a PNG: a look at a document with no window.
//!
//! `cargo run -p vi-rml --example snapshot -- [picture.png [document.rml [font.ttf ...]]]`: `.tmp/snapshot.png`
//! when no picture is named, and the demo document when no document is. The fonts are the ones the document names
//! beside Segoe UI.
#![allow(clippy::print_stdout, clippy::print_stderr)] // a program for the terminal

use std::{
  env,
  error::Error,
  fs::{self, File},
  io::BufWriter,
  path::{Path, PathBuf},
  process::ExitCode,
};

use vi_rml::{Device, Size, Ui};

const SIZE: Size = Size {
  width: 1280,
  height: 720,
};

fn main() -> ExitCode {
  let picture = env::args_os()
    .nth(1)
    .map_or_else(|| PathBuf::from(".tmp/snapshot.png"), PathBuf::from);
  let document = env::args_os().nth(2).map_or_else(
    || Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/demo/menu.rml"),
    PathBuf::from,
  );
  let fonts: Vec<PathBuf> = env::args_os().skip(3).map(PathBuf::from).collect();
  match snapshot(&picture, &document, &fonts) {
    Ok(()) => {
      println!("wrote {}", picture.display());
      ExitCode::SUCCESS
    }
    Err(error) => {
      eprintln!("snapshot: {error}");
      ExitCode::FAILURE
    }
  }
}

fn snapshot(picture: &Path, document: &Path, fonts: &[PathBuf]) -> Result<(), Box<dyn Error>> {
  let windows = PathBuf::from(env::var_os("WINDIR").ok_or("Windows does not say where it is installed")?).join("Fonts");

  let mut ui = Ui::in_memory(SIZE, Device::Hardware)?;
  ui.load_font(&windows.join("segoeui.ttf"), true)?;
  ui.load_font(&windows.join("segoeuib.ttf"), false)?;
  for font in fonts {
    ui.load_font(font, false)?;
  }
  ui.load_document(document)?;
  ui.render()?;
  let mut pixels = ui.pixels()?;

  // A PNG keeps colours as they are, not multiplied by the alpha as the frame has them.
  for pixel in pixels.chunks_exact_mut(4) {
    let alpha = u32::from(pixel[3]);
    if alpha > 0 {
      for colour in &mut pixel[..3] {
        *colour = u8::try_from(u32::from(*colour) * 255 / alpha).unwrap_or(u8::MAX);
      }
    }
  }

  if let Some(folder) = picture.parent() {
    fs::create_dir_all(folder)?;
  }
  let mut encoder = png::Encoder::new(BufWriter::new(File::create(picture)?), SIZE.width, SIZE.height);
  encoder.set_color(png::ColorType::Rgba);
  encoder.set_depth(png::BitDepth::Eight);
  encoder.write_header()?.write_image_data(&pixels)?;
  Ok(())
}
