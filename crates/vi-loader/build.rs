//! Makes this DLL a drop-in for a system DLL: every export of the system's
//! copy becomes a forwarder to it, under the same name and ordinal. Writes
//! `forwarders.rs`, which `src/lib.rs` includes.
//!
//! `VI_PROXY_DLL` names the DLL to stand in for, without its extension.

use std::env;
use std::fs;
use std::path::PathBuf;

use vi_core::pe::ImageView;

const DEFAULT_PROXY: &str = "xinput1_4";

fn main() {
    println!("cargo:rerun-if-env-changed=VI_PROXY_DLL");
    let dll = env::var("VI_PROXY_DLL").unwrap_or_else(|_| DEFAULT_PROXY.to_owned());

    let system_root = env::var("SystemRoot").expect("SystemRoot is set on Windows");
    let system_dir = PathBuf::from(system_root).join("System32");
    let path = system_dir.join(format!("{dll}.dll"));
    println!("cargo:rerun-if-changed={}", path.display());

    // The loader splits a forwarder at its first dot, so the path to the
    // system's copy can have none of its own.
    let target = system_dir.join(&dll).display().to_string();
    assert!(
        !target.contains('.'),
        "{target}: a dot in the path breaks export forwarding"
    );

    let data = fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let image =
        ImageView::from_file(&data).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let exports = image.exports();
    assert!(
        !exports.is_empty(),
        "{}: no exports to forward",
        path.display()
    );

    // The linker takes a forwarder only from the directives embedded in an
    // object file: the same text on its command line or in a .def file makes
    // it look for a symbol to export. So the directives go into a `.drectve`
    // section of this crate's own object code.
    let mut directives = String::new();
    for export in exports {
        let ordinal = export.ordinal;
        directives.push_str(&match export.name {
            // This DLL has an entry point of its own.
            Some("DllMain") => continue,
            Some(name) => format!(" /EXPORT:{name}={target}.{name},@{ordinal}"),
            None => {
                format!(" /EXPORT:ViProxyOrdinal{ordinal}={target}.#{ordinal},@{ordinal},NONAME")
            }
        });
    }
    assert!(
        !target.contains([' ', '"']),
        "{target}: the path needs quoting the directives do not do"
    );

    let source = format!(
        "#[used]\n#[unsafe(link_section = \".drectve\")]\nstatic FORWARDERS: [u8; {}] = *b\"{}\";\n",
        directives.len(),
        directives.escape_default(),
    );
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("cargo sets OUT_DIR"));
    fs::write(out_dir.join("forwarders.rs"), source).expect("OUT_DIR is writable");
}
