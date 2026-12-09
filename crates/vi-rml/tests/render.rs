//! Documents drawn into memory by the processor, so the pixels are the same on every machine.

use std::path::PathBuf;

use parking_lot::{Mutex, MutexGuard};
use vi_rml::{Device, Error, Size, Ui};

const SIZE: Size = Size {
  width: 200,
  height: 100,
};

/// A process has one `Ui` at a time, and the tests of a file run side by side: one at a time here.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn alone() -> MutexGuard<'static, ()> {
  ONE_AT_A_TIME.lock()
}

fn ui() -> Ui {
  Ui::in_memory(SIZE, Device::Software).expect("a Ui in memory")
}

/// RmlUi gives elements no styles of its own: a document says how its elements are laid out.
fn document(body: &str, rules: &str) -> String {
  format!(
    "<rml><head><style>body {{ display: block; width: 100%; height: 100%; }} div {{ display: block; }} \
     {rules}</style></head><body>{body}</body></rml>"
  )
}

fn pixel(pixels: &[u8], x: u32, y: u32) -> [u8; 4] {
  let at = (y * SIZE.width + x) as usize * 4;
  [pixels[at], pixels[at + 1], pixels[at + 2], pixels[at + 3]]
}

fn drawn(ui: &mut Ui) -> Vec<u8> {
  ui.render().expect("a frame");
  ui.pixels().expect("the frame's pixels")
}

/// Windows' own font, which every Windows has.
fn system_font() -> PathBuf {
  let windows = std::env::var_os("WINDIR").expect("Windows says where it is installed");
  PathBuf::from(windows).join("Fonts").join("segoeui.ttf")
}

#[test]
fn a_document_is_drawn_where_its_elements_are_and_nothing_anywhere_else() {
  let _alone = alone();
  let mut ui = ui();
  let rules = "#solid { position: absolute; left: 20px; top: 10px; width: 100px; height: 50px; background: #ff0000; } \
               #half { position: absolute; left: 150px; top: 60px; width: 40px; height: 30px; background: #0000ff80; }";
  let rml = document(r#"<div id="solid"/><div id="half"/>"#, rules);
  ui.load_document_text(&rml, "test.rml").expect("the document");

  let pixels = drawn(&mut ui);
  assert_eq!(pixels.len(), 200 * 100 * 4);
  assert_eq!(pixel(&pixels, 2, 2), [0, 0, 0, 0], "nothing where no element is");
  assert_eq!(pixel(&pixels, 70, 35), [255, 0, 0, 255], "inside the solid box");
  assert_eq!(pixel(&pixels, 125, 35), [0, 0, 0, 0], "just right of it");
  // Half see-through blue: the colour comes multiplied by the alpha, as a composed window wants it.
  let [red, green, blue, alpha] = pixel(&pixels, 170, 75);
  assert_eq!((red, green), (0, 0));
  assert!(
    (127..=129).contains(&blue) && (127..=129).contains(&alpha),
    "{blue} {alpha}"
  );
}

#[test]
fn text_is_drawn_in_a_loaded_font() {
  let _alone = alone();
  let mut ui = ui();
  ui.load_font(&system_font(), true).expect("the system's font");
  let rules = "body { font-family: \"Segoe UI\"; font-size: 40px; color: #ffffff; }";
  ui.load_document_text(&document("Привіт", rules), "test.rml")
    .expect("the document");

  let pixels = drawn(&mut ui);
  let inked = pixels.chunks_exact(4).filter(|pixel| pixel[3] > 200).count();
  let empty = pixels.chunks_exact(4).filter(|pixel| pixel[3] == 0).count();
  assert!(inked > 300, "letters leave ink: {inked} pixels");
  assert!(empty > 10_000, "and most of the picture stays empty: {empty} pixels");
}

#[test]
fn what_an_element_holds_and_its_classes_change_the_next_frame() {
  let _alone = alone();
  let mut ui = ui();
  let rules = "#box { position: absolute; left: 0px; top: 0px; width: 50px; height: 50px; background: #00ff00; } \
               #box.wide { width: 150px; } \
               #inner { position: absolute; left: 0px; top: 60px; width: 30px; height: 30px; background: #ff0000; }";
  let rml = document(r#"<div id="box"/><div id="holder"/>"#, rules);
  let document = ui.load_document_text(&rml, "test.rml").expect("the document");
  let before = drawn(&mut ui);
  assert_eq!(pixel(&before, 100, 25), [0, 0, 0, 0]);
  assert_eq!(pixel(&before, 15, 75), [0, 0, 0, 0]);

  ui.set_class(document, "box", "wide", true).expect("the class");
  ui.set_inner_rml(document, "holder", r#"<div id="inner"/>"#)
    .expect("the content");
  let after = drawn(&mut ui);
  assert_eq!(pixel(&after, 100, 25), [0, 255, 0, 255], "the box is wide now");
  assert_eq!(
    pixel(&after, 15, 75),
    [255, 0, 0, 255],
    "and the holder has its new element"
  );

  ui.show_document(document, false).expect("hiding");
  assert_eq!(
    pixel(&drawn(&mut ui), 100, 25),
    [0, 0, 0, 0],
    "a hidden document draws nothing"
  );
  ui.close_document(document).expect("closing");
  assert!(matches!(
    ui.set_class(document, "box", "wide", false),
    Err(Error::NotFound)
  ));
}

#[test]
fn what_cannot_be_done_is_an_error_that_says_which() {
  let _alone = alone();
  let mut ui = ui();
  assert!(matches!(Ui::in_memory(SIZE, Device::Software), Err(Error::Busy)));
  assert!(matches!(
    ui.load_document("no such file.rml".as_ref()),
    Err(Error::Refused { .. })
  ));
  assert!(matches!(
    ui.load_font("no such font.ttf".as_ref(), false),
    Err(Error::Refused { .. })
  ));
  let rml = document("", "");
  let document = ui.load_document_text(&rml, "test.rml").expect("the document");
  assert!(matches!(
    ui.set_inner_rml(document, "nobody", "x"),
    Err(Error::NotFound)
  ));
  let none = Size { width: 0, height: 10 };
  assert!(matches!(ui.resize(none), Err(Error::Size(size)) if size == none));

  drop(ui);
  Ui::in_memory(SIZE, Device::Software).expect("a Ui again, once the first is gone");
}

#[test]
fn a_resized_ui_draws_at_its_new_size() {
  let _alone = alone();
  let mut ui = ui();
  let rules = "#all { position: absolute; left: 0px; top: 0px; width: 100%; height: 100%; background: #ffffff; }";
  ui.load_document_text(&document(r#"<div id="all"/>"#, rules), "test.rml")
    .expect("the document");
  let larger = Size {
    width: 320,
    height: 240,
  };
  ui.resize(larger).expect("the new size");
  assert_eq!(ui.size(), larger);

  let pixels = drawn(&mut ui);
  assert_eq!(pixels.len(), 320 * 240 * 4);
  assert_eq!(
    &pixels[pixels.len() - 4..],
    [255, 255, 255, 255],
    "drawn to the last pixel"
  );
}

#[test]
fn a_property_of_an_elements_own_style_moves_it_and_one_that_is_none_is_refused() {
  let _alone = alone();
  let mut ui = ui();
  let rules = "#box { position: absolute; left: 0px; top: 0px; width: 20px; height: 20px; background: #ff0000; }";
  let document = ui
    .load_document_text(&document(r#"<div id="box"/>"#, rules), "test.rml")
    .expect("the document");
  assert_eq!(pixel(&drawn(&mut ui), 10, 10), [255, 0, 0, 255]);

  ui.set_property(document, "box", "left", "150px").expect("the property");
  ui.set_property(document, "box", "top", "60px").expect("the property");
  let moved = drawn(&mut ui);
  assert_eq!(pixel(&moved, 10, 10), [0, 0, 0, 0], "it is no longer where it was");
  assert_eq!(
    pixel(&moved, 160, 70),
    [255, 0, 0, 255],
    "but where its style now puts it"
  );

  ui.set_property(document, "box", "display", "none")
    .expect("the property");
  assert_eq!(
    pixel(&drawn(&mut ui), 160, 70),
    [0, 0, 0, 0],
    "and it can be taken out of the picture"
  );
  assert!(matches!(
    ui.set_property(document, "box", "no-such-property", "1px"),
    Err(Error::Refused { .. })
  ));
  assert!(matches!(
    ui.set_property(document, "nobody", "left", "1px"),
    Err(Error::NotFound)
  ));
}
