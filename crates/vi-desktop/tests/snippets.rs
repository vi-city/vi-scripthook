use std::{
  fs,
  path::{Path, PathBuf},
};

use vi_desktop::snippets::{Content, SnippetError, Snippets};

/// A folder of the test's own, empty.
fn folder(test: &str) -> PathBuf {
  let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("snippets").join(test);
  // Left by an earlier run; not being there is as good as being removed.
  let _ = fs::remove_dir_all(&dir);
  fs::create_dir_all(&dir).expect("the test's folder can be made");
  dir
}

#[test]
fn every_file_is_listed_and_one_that_is_not_text_is_told_by_its_size() {
  let files = Snippets::new(folder("every file"));
  files.write("menu/main.js", "ui.load('menu.rml');").expect("writable");
  files
    .write("menu/menu.rml", "<rml/>")
    .expect("a document is a file as any");
  files.create("menu/LICENSE").expect("a name needs no ending");
  let font = files.dir().join("menu").join("fonts");
  fs::create_dir_all(&font).expect("a folder");
  fs::write(font.join("own.ttf"), [0u8, 1, 0, 0, 0xFF, 0xFE]).expect("writable");
  assert_eq!(
    files.list().expect("readable"),
    ["menu/fonts/own.ttf", "menu/LICENSE", "menu/main.js", "menu/menu.rml"]
  );

  assert_eq!(
    files.content("menu/menu.rml").expect("readable"),
    Content::Text("<rml/>".to_owned())
  );
  assert_eq!(
    files.content("menu/fonts/own.ttf").expect("readable"),
    Content::Bytes(6)
  );
  assert!(matches!(
    files.read("menu/fonts/own.ttf"),
    Err(SnippetError::NotText(_))
  ));
  assert_eq!(
    files.place_of("menu/fonts/own.ttf").expect("a name"),
    font.join("own.ttf")
  );
}

#[test]
fn a_file_is_a_file_of_the_folder_or_of_a_folder_in_it_and_nothing_else() {
  let snippets = Snippets::new(folder("names"));
  for name in [
    "",
    ".js",
    ".gitignore",
    r"..\a.js",
    "../a.js",
    "sub/../a.js",
    "/a.js",
    "a//b.js",
    r"sub\a.js",
    "a:b.js",
    " a.js",
    "a..js",
    "con?.js",
    ".hidden/a.js",
    "sub/",
  ] {
    assert!(
      matches!(snippets.create(name), Err(SnippetError::Name(_))),
      "{name:?} is not a file's name"
    );
  }
  snippets.create("b.js").expect("a new name");
  snippets.create("A.js").expect("a new name");
  assert!(matches!(snippets.create("b.js"), Err(SnippetError::Exists(_))));
  fs::write(snippets.dir().join(".hidden"), "a dot hides it").expect("writable");
  assert_eq!(snippets.list().expect("readable"), ["A.js", "b.js"]);

  assert!(matches!(snippets.rename("A.js", "b.js"), Err(SnippetError::Exists(_))));
  snippets.rename("A.js", "a.js").expect("a change of case is no clash");
  snippets.rename("a.js", "c.js").expect("a free name");
  snippets.delete("b.js").expect("it is there");
  assert_eq!(snippets.list().expect("readable"), ["c.js"]);

  snippets.create("racing/track/layout.js").expect("its folders are made");
  snippets
    .write("racing/main.js", "import './track/layout.js';")
    .expect("writable");
  assert_eq!(
    snippets.list().expect("readable"),
    ["c.js", "racing/main.js", "racing/track/layout.js"]
  );
  snippets
    .rename("racing/track/layout.js", "racing/layout.js")
    .expect("moved up");
  let (files, folders) = snippets.tree().expect("readable");
  assert_eq!(files, ["c.js", "racing/layout.js", "racing/main.js"]);
  assert_eq!(folders, ["racing", "racing/track"], "a folder left empty stays");

  snippets.create_folder("racing/audio").expect("an empty folder");
  assert!(matches!(
    snippets.create_folder("racing/audio"),
    Err(SnippetError::Exists(_))
  ));
  for bad in ["", "../out", "racing/../out", "racing//x", ".hidden"] {
    assert!(
      matches!(snippets.create_folder(bad), Err(SnippetError::Name(_))),
      "{bad:?}"
    );
  }
  snippets.rename_folder("racing/audio", "racing/sound").expect("renamed");
  snippets
    .rename_folder("racing", "drift")
    .expect("renamed with what is in it");
  assert_eq!(snippets.files_in("drift").expect("readable"), 2);
  assert_eq!(snippets.delete_folder("drift").expect("deleted"), 2);
  assert_eq!(
    snippets.tree().expect("readable"),
    (vec!["c.js".to_owned()], Vec::new())
  );
}
