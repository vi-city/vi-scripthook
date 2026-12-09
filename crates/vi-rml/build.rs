//! Builds what is C and C++ here: FreeType, RmlUi with its DirectX 11 renderer, and the layer of `cpp/` between
//! them and Rust. All three come as source (`vendor/` holds the two libraries as submodules), so a build needs the
//! C++ compiler Rust's own target already asks for, and nothing else.

use std::{
  fs, io,
  path::{Path, PathBuf},
};

const RMLUI: &str = "vendor/RmlUi";
const FREETYPE: &str = "vendor/freetype";
const LAYER: &str = "cpp";
/// What `Rml::GetVersion` answers: the tag `vendor/RmlUi` is at.
const RMLUI_VERSION: &str = "\"6.3\"";

/// FreeType's modules as its own default configuration lists them (`include/freetype/config/ftmodule.h`): leaving
/// one out leaves a name the others ask for.
const FREETYPE_SOURCES: &[&str] = &[
  "autofit/autofit.c",
  "base/ftbase.c",
  "base/ftbbox.c",
  "base/ftbdf.c",
  "base/ftbitmap.c",
  "base/ftcid.c",
  "base/ftdebug.c",
  "base/ftfstype.c",
  "base/ftgasp.c",
  "base/ftglyph.c",
  "base/ftgxval.c",
  "base/ftinit.c",
  "base/ftmm.c",
  "base/ftotval.c",
  "base/ftpatent.c",
  "base/ftpfr.c",
  "base/ftstroke.c",
  "base/ftsynth.c",
  "base/ftsystem.c",
  "base/fttype1.c",
  "base/ftwinfnt.c",
  "bdf/bdf.c",
  "bzip2/ftbzip2.c",
  "cache/ftcache.c",
  "cff/cff.c",
  "cid/type1cid.c",
  "gzip/ftgzip.c",
  "lzw/ftlzw.c",
  "pcf/pcf.c",
  "pfr/pfr.c",
  "psaux/psaux.c",
  "pshinter/pshinter.c",
  "psnames/psnames.c",
  "raster/raster.c",
  "sdf/sdf.c",
  "sfnt/sfnt.c",
  "smooth/smooth.c",
  "svg/svg.c",
  "truetype/truetype.c",
  "type1/type1.c",
  "type42/type42.c",
  "winfonts/winfnt.c",
];

/// The folders of RmlUi's core, as `Source/Core/CMakeLists.txt` builds it with FreeType as its font engine.
const RMLUI_FOLDERS: &[&str] = &[
  "Source/Core",
  "Source/Core/Elements",
  "Source/Core/Layout",
  "Source/Core/FontEngineDefault",
];

fn main() -> io::Result<()> {
  for path in [RMLUI, FREETYPE, LAYER, "build.rs"] {
    println!("cargo:rerun-if-changed={path}");
  }
  if !Path::new(RMLUI).join("Include").is_dir() || !Path::new(FREETYPE).join("include").is_dir() {
    return Err(io::Error::other(
      "vendor/RmlUi or vendor/freetype is empty: run `git submodule update --init`",
    ));
  }
  let release = std::env::var("PROFILE").is_ok_and(|profile| profile == "release");

  let mut freetype = cc::Build::new();
  freetype
    .warnings(false)
    .include(Path::new(FREETYPE).join("include"))
    .define("FT2_BUILD_LIBRARY", None)
    .files(
      FREETYPE_SOURCES
        .iter()
        .map(|source| Path::new(FREETYPE).join("src").join(source)),
    );
  freetype.compile("vi_rml_freetype");

  let mut rmlui = cc::Build::new();
  rmlui
    .cpp(true)
    .std("c++17")
    .warnings(false)
    .flag_if_supported("/utf-8")
    .flag_if_supported("/bigobj")
    .include(Path::new(RMLUI).join("Include"))
    .include(Path::new(RMLUI).join("Backends"))
    .include(Path::new(FREETYPE).join("include"))
    .define("RMLUI_STATIC_LIB", None)
    .define("RMLUI_FONT_ENGINE_FREETYPE", None)
    .define("RMLUI_VERSION", RMLUI_VERSION)
    .define("NOMINMAX", None)
    .define("WIN32_LEAN_AND_MEAN", None);
  if release {
    // Without it RmlUi keeps its assertions, which stop a program that has no debugger.
    rmlui.define("NDEBUG", None);
  }
  for folder in RMLUI_FOLDERS {
    rmlui.files(sources(&Path::new(RMLUI).join(folder))?);
  }
  rmlui.file(Path::new(RMLUI).join("Backends/RmlUi_Renderer_DX11.cpp"));
  rmlui.files(sources(Path::new(LAYER))?);
  rmlui.compile("vi_rml_cpp");

  for library in ["d3d11", "d3d12", "dxgi", "d3dcompiler", "dcomp", "dxguid", "user32"] {
    println!("cargo:rustc-link-lib={library}");
  }
  Ok(())
}

/// The C++ files of one folder, not of the folders in it, in a fixed order.
fn sources(folder: &Path) -> io::Result<Vec<PathBuf>> {
  let mut found = Vec::new();
  for entry in fs::read_dir(folder)? {
    let path = entry?.path();
    if path.extension().is_some_and(|extension| extension == "cpp") {
      found.push(path);
    }
  }
  found.sort();
  Ok(found)
}
