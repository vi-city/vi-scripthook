use std::{
  fs,
  path::{Path, PathBuf},
  time::Duration,
};

use vi_js::{Folder, Folders};
use vi_scripthook::config::{self, Config, ConfigError, Level, Loaded};

/// A folder of the test's own, empty.
fn folder(test: &str) -> PathBuf {
  let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("config").join(test);
  // Left by an earlier run; not being there is as good as being removed.
  let _ = fs::remove_dir_all(&dir);
  fs::create_dir_all(&dir).expect("the test's folder can be made");
  dir
}

#[test]
fn the_file_written_by_default_says_the_defaults() {
  let config = Config::parse(config::DEFAULT).expect("the default file reads");

  assert_eq!(config, Config::default());
  assert_eq!(config.link.pipe, vi_link::PIPE);
  let home = Path::new("mods");
  let folders = Folders {
    folders: vec![Folder {
      dir: home.join("scripts"),
      only: None,
    }],
    off_dir: home.to_owned(),
  };
  assert_eq!(config.folders(home), folders);
  assert_eq!(config.reload_key().expect("a key"), Some(11));
  assert_eq!(config.budget(), Duration::from_millis(200));
  assert_eq!(
    (config.log.level, config.mcp.enabled, config.mcp.port),
    (Level::Info, true, vi_link::MCP_PORT)
  );
}

#[test]
fn a_file_of_some_settings_keeps_the_defaults_of_the_others() {
  let config = Config::parse("[mcp]\nenabled = false\n\n[scripts]\nreload_key = \"f5\"\n").expect("reads");

  assert!(!config.mcp.enabled);
  assert_eq!(config.mcp.port, vi_link::MCP_PORT);
  assert_eq!(config.reload_key().expect("a key"), Some(5));
  assert_eq!(config.log, Config::default().log);
}

#[test]
fn no_reload_key_is_an_empty_one() {
  let config = Config::parse("[scripts]\nreload_key = \"\"\n").expect("reads");

  assert_eq!(config.reload_key().expect("none is a choice"), None);
}

#[test]
fn a_wrong_setting_is_refused_with_what_is_wrong() {
  let refused = |text: &str| Config::parse(text).expect_err("refused").to_string();

  assert!(
    refused("[mcp]\nprot = 1\n").contains("prot"),
    "a name mistyped is named"
  );
  assert!(refused("[scripts]\nreload_key = \"F25\"\n").contains("F1 to F24"));
  assert!(refused("[scripts]\nreload_key = \"Space\"\n").contains("Space"));
  assert!(refused("[scripts]\nbudget_ms = 0\n").contains("between 1 and"));
  assert!(refused("[mcp]\nport = 0\n").contains("no port"));
  assert!(refused("[log]\nlevel = \"loud\"\n").contains("loud"));
  assert!(refused("[link]\npipe = 'vi-scripthook'\n").contains("no pipe's name"));
}

#[test]
fn without_a_file_the_defaults_are_written_and_used() {
  let dir = folder("written");

  let loaded = config::load(&dir);

  assert!(matches!(loaded, Loaded::Written(_)), "{loaded:?}");
  assert_eq!(loaded.config(), Config::default());
  assert_eq!(
    fs::read_to_string(dir.join(config::FILE)).expect("written"),
    config::DEFAULT
  );
  assert!(matches!(config::load(&dir), Loaded::Read(_)), "and read the next time");
}

#[test]
fn a_wrong_file_is_left_as_it_is_and_the_defaults_are_used() {
  let dir = folder("wrong");
  fs::write(dir.join(config::FILE), "[mcp]\nport = \"many\"\n").expect("writable");

  let loaded = config::load(&dir);

  assert!(
    matches!(loaded, Loaded::Defaults(ConfigError::Unreadable(_))),
    "{loaded:?}"
  );
  assert_eq!(loaded.config(), Config::default());
  assert_eq!(
    fs::read_to_string(dir.join(config::FILE)).expect("readable"),
    "[mcp]\nport = \"many\"\n",
    "the person's file is not overwritten"
  );
}

#[test]
fn the_folders_of_scripts_are_from_the_settings_folder_unless_absolute() {
  let absolute = folder("elsewhere");
  let text = format!(
    "[[scripts.folder]]\ndir = \"mine/scripts\"\n\n[[scripts.folder]]\ndir = '{}'\nonly = [\"noclip\"]\n",
    absolute.display()
  );
  let home = Path::new("mods");

  let folders = Config::parse(&text).expect("reads").folders(home);

  assert_eq!(
    folders.off_dir, home,
    "one list of scripts turned off, for all the folders"
  );
  assert_eq!(
    folders.folders,
    [
      Folder {
        dir: home.join("mine").join("scripts"),
        only: None
      },
      Folder {
        dir: absolute,
        only: Some(vec!["noclip".to_owned()])
      },
    ]
  );
}

#[test]
fn settings_that_name_no_folder_of_scripts_are_refused() {
  let refused = Config::parse("[scripts]\nfolder = []\n").expect_err("nothing to load from");

  assert!(refused.to_string().contains("names no folder"), "{refused}");
}
