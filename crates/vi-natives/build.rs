use std::{env, fs, path::PathBuf};

fn main() {
  println!("cargo:rerun-if-env-changed=VI_NATIVES_CATALOG");
  let catalog = env::var_os("VI_NATIVES_CATALOG").map_or_else(default_catalog, PathBuf::from);
  let patches = catalog.with_file_name("native-patches.json");
  println!("cargo:rerun-if-changed={}", catalog.display());
  println!("cargo:rerun-if-changed={}", patches.display());

  let catalog_text = fs::read_to_string(&catalog).unwrap_or_else(|error| {
    panic!(
      "{}: {error}\nvi-natives is generated from the native catalog. Put natives.json there, or name it with \
       VI_NATIVES_CATALOG.",
      catalog.display()
    )
  });
  let patches_text = patches
    .exists()
    .then(|| fs::read_to_string(&patches).unwrap_or_else(|error| panic!("{}: {error}", patches.display())));

  let source = vi_natives_gen::generate(&catalog_text, patches_text.as_deref())
    .unwrap_or_else(|error| panic!("{}: {error}", catalog.display()));
  let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
  fs::write(out_dir.join("natives.rs"), source).expect("OUT_DIR is writable");
}

/// The game's files sit two folders above the workspace (AGENTS.md).
fn default_catalog() -> PathBuf {
  let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"));
  manifest.join("../../../../natives/natives.json")
}
