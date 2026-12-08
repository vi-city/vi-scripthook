use crate::{
  catalog::Pointee,
  kind::{Param, Plain, Ret},
};

pub struct Wrapper {
  pub hash: u64,
  pub namespace: String,
  pub command: String,
  pub confidence: String,
  pub function: String,
  pub params: Vec<(String, Param)>,
  pub ret: Ret,
}

/// What one parameter adds to a wrapper's body. Locals start with `__`, which no parameter name does.
#[derive(Default)]
struct Passing {
  before: Vec<String>,
  cells: Vec<String>,
  after: Vec<String>,
}

fn plain_type(plain: Plain) -> String {
  match plain {
    Plain::Int { wide: false } => "i32".to_owned(),
    Plain::Int { wide: true } => "i64".to_owned(),
    Plain::Float => "f32".to_owned(),
    Plain::Bool => "bool".to_owned(),
    Plain::Hash { wide: false } => "u32".to_owned(),
    Plain::Hash { wide: true } | Plain::Raw => "u64".to_owned(),
    Plain::Vector3 => "crate::Vector3".to_owned(),
    Plain::Handle(name) | Plain::Scalar(name) => format!("crate::{name}"),
  }
}

fn pointee_type(pointee: Pointee) -> &'static str {
  match pointee {
    Pointee::Vector3 => "crate::Vector3",
    Pointee::Float => "f32",
    Pointee::Int => "i32",
    Pointee::Bool32 | Pointee::Bool8 => "bool",
    Pointee::Hash32 => "u32",
    Pointee::Hash64 => "u64",
  }
}

fn param_type(param: Param) -> String {
  match param {
    Param::Plain(plain) => plain_type(plain),
    Param::Text => "&::core::ffi::CStr".to_owned(),
    Param::Pointer { constant: true } => "*const ::core::ffi::c_void".to_owned(),
    Param::Pointer { constant: false } => "*mut ::core::ffi::c_void".to_owned(),
    Param::Out { pointee, .. } | Param::Declared(pointee) => format!("&mut {}", pointee_type(pointee)),
  }
}

fn ret_type(ret: Ret) -> Option<String> {
  match ret {
    Ret::Void => None,
    Ret::Plain(Plain::Handle(name)) => Some(format!("Option<crate::{name}>")),
    Ret::Plain(plain) => Some(plain_type(plain)),
  }
}

fn pass_plain(name: &str, index: usize, plain: Plain) -> Passing {
  let one = |cell: String| Passing {
    cells: vec![cell],
    ..Passing::default()
  };
  match plain {
    Plain::Int { wide: false } => one(format!("i64::from({name}) as u64")),
    Plain::Int { wide: true } => one(format!("{name} as u64")),
    Plain::Float => one(format!("u64::from({name}.to_bits())")),
    Plain::Bool | Plain::Hash { wide: false } => one(format!("u64::from({name})")),
    Plain::Hash { wide: true } | Plain::Raw => one(name.to_owned()),
    Plain::Scalar(_) => one(format!("{name}.to_cell()")),
    Plain::Vector3 | Plain::Handle(_) => Passing {
      before: vec![format!("let __p{index} = {name}.to_cells();")],
      cells: vec![format!("__p{index}[0]"), format!("__p{index}[1]")],
      after: Vec::new(),
    },
  }
}

/// For a pointee Rust's own type does not match in size (the handler writes 16 bytes for a vector, and 4 or 1 for a
/// boolean): the type of a temporary, how to fill it from the caller's value, its address as a cell, and the caller's
/// value read back from it.
fn temporary(pointee: Pointee, name: &str, local: &str) -> Option<(&'static str, String, String, String)> {
  let address = format!("&raw mut {local} as u64");
  match pointee {
    Pointee::Vector3 => Some((
      "[f32; 4]",
      format!("{name}.to_lanes()"),
      format!("{local}.as_mut_ptr() as u64"),
      format!("crate::Vector3::from_lanes({local})"),
    )),
    Pointee::Bool32 => Some(("u32", format!("u32::from(*{name})"), address, format!("{local} != 0"))),
    Pointee::Bool8 => Some(("u8", format!("u8::from(*{name})"), address, format!("{local} != 0"))),
    Pointee::Float | Pointee::Int | Pointee::Hash32 | Pointee::Hash64 => None,
  }
}

/// An unchecked pointer goes through a 16-byte temporary filled from the caller's value and read back after the
/// call: the handler may read it or write it, and may write a whole vector where the catalog says `float`.
fn pass_declared(pointee: Pointee, name: &str, local: &str) -> Passing {
  let first = format!("{local}[0]");
  let (ty, from_caller, to_caller) = match pointee {
    Pointee::Vector3 => (
      "[f32; 4]",
      format!("{name}.to_lanes()"),
      format!("crate::Vector3::from_lanes({local})"),
    ),
    Pointee::Float => ("[f32; 4]", format!("[*{name}, 0.0, 0.0, 0.0]"), first),
    Pointee::Int => ("[i32; 4]", format!("[*{name}, 0, 0, 0]"), first),
    Pointee::Hash32 => ("[u32; 4]", format!("[*{name}, 0, 0, 0]"), first),
    Pointee::Hash64 => ("[u64; 2]", format!("[*{name}, 0]"), first),
    Pointee::Bool32 | Pointee::Bool8 => (
      "[u32; 4]",
      format!("[u32::from(*{name}), 0, 0, 0]"),
      format!("{first} != 0"),
    ),
  };
  Passing {
    before: vec![format!("let mut {local}: {ty} = {from_caller};")],
    cells: vec![format!("{local}.as_mut_ptr() as u64")],
    after: vec![format!("*{name} = {to_caller};")],
  }
}

fn pass(name: &str, index: usize, param: Param) -> Passing {
  let one = |cell: String| Passing {
    cells: vec![cell],
    ..Passing::default()
  };
  let local = format!("__p{index}");
  match param {
    Param::Plain(plain) => pass_plain(name, index, plain),
    Param::Text => Passing {
      before: vec![format!("let {local} = crate::VmString::new({name});")],
      cells: vec![format!("{local}.as_cell()")],
      after: Vec::new(),
    },
    Param::Pointer { .. } => one(format!("{name} as u64")),
    Param::Declared(pointee) => pass_declared(pointee, name, &local),
    Param::Out { pointee, inout } => match temporary(pointee, name, &local) {
      None => one(format!("::core::ptr::from_mut({name}) as u64")),
      Some((ty, from_caller, cell, to_caller)) => {
        let initial = if inout {
          from_caller
        } else {
          "Default::default()".to_owned()
        };
        Passing {
          before: vec![format!("let mut {local}: {ty} = {initial};")],
          cells: vec![cell],
          after: vec![format!("*{name} = {to_caller};")],
        }
      }
    },
  }
}

fn returned(ret: Ret) -> Option<String> {
  let Ret::Plain(plain) = ret else { return None };
  Some(match plain {
    Plain::Int { wide: false } => "__ret[0] as i32".to_owned(),
    Plain::Int { wide: true } => "__ret[0] as i64".to_owned(),
    Plain::Float => "f32::from_bits(__ret[0] as u32)".to_owned(),
    Plain::Bool => "__ret[0] != 0".to_owned(),
    Plain::Hash { wide: false } => "__ret[0] as u32".to_owned(),
    Plain::Hash { wide: true } | Plain::Raw => "__ret[0]".to_owned(),
    Plain::Vector3 => "crate::Vector3::from_cells(__ret)".to_owned(),
    Plain::Handle(name) => format!("crate::{name}::from_cells(__ret)"),
    Plain::Scalar(name) => format!("crate::{name}::from_cell(__ret[0])"),
  })
}

fn function(wrapper: &Wrapper) -> String {
  let passings: Vec<Passing> = wrapper
    .params
    .iter()
    .enumerate()
    .map(|(index, (name, param))| pass(name, index, *param))
    .collect();
  let signature: Vec<String> = wrapper
    .params
    .iter()
    .map(|(name, param)| format!("{name}: {}", param_type(*param)))
    .collect();
  let cells: Vec<&str> = passings
    .iter()
    .flat_map(|passing| &passing.cells)
    .map(String::as_str)
    .collect();
  let ret_cells = match wrapper.ret {
    Ret::Void => 0,
    Ret::Plain(plain) => plain.cells(),
  };

  let mut body: Vec<String> = passings.iter().flat_map(|passing| passing.before.clone()).collect();
  if !cells.is_empty() {
    body.push(format!("let mut __args = [{}];", cells.join(", ")));
  }
  if ret_cells != 0 {
    body.push(format!("let mut __ret = [0u64; {ret_cells}];"));
  }
  body.push("// SAFETY: the caller's, by this function's contract.".to_owned());
  body.push(format!(
    "unsafe {{ crate::invoke(0x{:016X}, &mut {}, &mut {}) }};",
    wrapper.hash,
    if cells.is_empty() { "[]" } else { "__args" },
    if ret_cells == 0 { "[]" } else { "__ret" },
  ));
  body.extend(passings.iter().flat_map(|passing| passing.after.clone()));
  body.extend(returned(wrapper.ret));

  format!(
    "/// `{}` (`0x{:016X}`). Catalog confidence: `{}`.\n///\n/// # Safety\n///\n/// See the crate's documentation.\n\
     #[inline]\npub unsafe fn {}({}){} {{\n  {}\n}}\n",
    wrapper.command,
    wrapper.hash,
    wrapper.confidence,
    wrapper.function,
    signature.join(", "),
    ret_type(wrapper.ret).map_or_else(String::new, |ty| format!(" -> {ty}")),
    body.join("\n  "),
  )
}

const HEADER: &str = "// Generated by `cargo xtask natives` from the native catalog. Not edited by hand.\n\n";

/// One file of the `generated` module of `vi-natives`.
#[derive(Debug, PartialEq, Eq)]
pub struct GeneratedFile {
  pub name: String,
  pub source: String,
}

fn value_info(plain: Plain) -> String {
  match plain {
    Plain::Int { wide } => format!("V::Int {{ wide: {wide} }}"),
    Plain::Float => "V::Float".to_owned(),
    Plain::Bool => "V::Bool".to_owned(),
    Plain::Hash { wide } => format!("V::Hash {{ wide: {wide} }}"),
    Plain::Raw => "V::Raw".to_owned(),
    Plain::Vector3 => "V::Vector3".to_owned(),
    Plain::Handle(_) => "V::Entity".to_owned(),
    Plain::Scalar(_) => "V::Handle".to_owned(),
  }
}

fn param_info(param: Param) -> String {
  let reference =
    |pointee: Pointee, access: &str| format!("P::Reference {{ pointee: T::{pointee:?}, access: A::{access} }}");
  match param {
    Param::Plain(plain) => format!("P::Value({})", value_info(plain)),
    Param::Text => "P::Text".to_owned(),
    Param::Pointer { .. } => "P::Pointer".to_owned(),
    Param::Out { pointee, inout: false } => reference(pointee, "Out"),
    Param::Out { pointee, inout: true } => reference(pointee, "InOut"),
    Param::Declared(pointee) => reference(pointee, "Unchecked"),
  }
}

/// The signature of a wrapper as data, for a host that passes values it only knows at run time.
fn info(wrapper: &Wrapper) -> String {
  let params: Vec<String> = wrapper
    .params
    .iter()
    .map(|(name, param)| format!("(\"{name}\", {})", param_info(*param)))
    .collect();
  let ret = match wrapper.ret {
    Ret::Void => "None".to_owned(),
    Ret::Plain(plain) => format!("Some({})", value_info(plain)),
  };
  format!(
    "  crate::NativeInfo {{ namespace: \"{}\", name: \"{}\", hash: 0x{:016X}, confidence: \"{}\", params: &[{}], \
     ret: {ret} }},\n",
    wrapper.namespace,
    wrapper.command,
    wrapper.hash,
    wrapper.confidence,
    params.join(", "),
  )
}

/// A file of wrappers per namespace, and `mod.rs` with the modules and the table of what was wrapped. `wrappers` are
/// grouped by namespace, and `module` gives the module of one.
pub fn emit(wrappers: &[Wrapper], module: impl Fn(&str) -> String) -> Vec<GeneratedFile> {
  let mut index = format!(
    "//! `unsafe`: every wrapper runs a handler of the game.\n\n{HEADER}#![allow(unsafe_code)]\n\
     #![allow(clippy::too_many_arguments, reason = \"a wrapper takes what the command takes\")]\n\n\
     #[allow(unused_imports, reason = \"which of them the table uses depends on the catalog\")]\n\
     use crate::signature::{{Access as A, Param as P, Pointee as T, Value as V}};\n\n"
  );
  let mut files = Vec::new();
  for group in wrappers.chunk_by(|a, b| a.namespace == b.namespace) {
    let module = module(&group[0].namespace);
    index.push_str(&format!("pub mod {module};\n"));
    let functions: Vec<String> = group.iter().map(function).collect();
    files.push(GeneratedFile {
      name: format!("{module}.rs"),
      source: format!("{HEADER}{}", functions.join("\n")),
    });
  }
  // One entry a line: rustfmt would spread each over many.
  index.push_str("\n#[rustfmt::skip]\npub static NATIVES: &[crate::NativeInfo] = &[\n");
  index.extend(wrappers.iter().map(info));
  index.push_str("];\n");
  files.push(GeneratedFile {
    name: "mod.rs".to_owned(),
    source: index,
  });
  files
}
