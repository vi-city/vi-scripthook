use std::{collections::HashMap, fmt};

use serde_json::Value as Json;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Native {
  pub hash: u64,
  pub namespace: String,
  pub name: String,
  pub confidence: String,
  pub params: Vec<Value>,
  pub ret: Value,
}

impl Native {
  pub fn is_named(&self) -> bool {
    let name = self.name.trim_start_matches('_');
    let digits = name.strip_prefix("0x").or_else(|| name.strip_prefix("0X"));
    !digits.is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_hexdigit()))
  }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Value {
  pub name: String,
  pub ty: String,
  pub cells: u32,
  pub evidence: String,
}

impl Value {
  pub fn has_evidence(&self, hint: &str) -> bool {
    self.evidence.split(" | ").any(|found| found == hint)
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pointee {
  Vector3,
  Float,
  Int,
  Bool32,
  Bool8,
  Hash32,
  Hash64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Patch {
  Text,
  Out {
    pointee: Pointee,
    inout: bool,
  },
  /// The value is of another type than the catalog made of it, and may have a better name. The catalog tells a
  /// vector from an entity by guessing: both are two cells.
  Value {
    ty: String,
    name: Option<String>,
  },
}

pub type Patches = HashMap<u64, HashMap<String, Patch>>;

#[derive(Debug, PartialEq, Eq)]
pub enum CatalogError {
  Json(String),
  Shape { entry: String, problem: &'static str },
}

impl fmt::Display for CatalogError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      CatalogError::Json(error) => write!(f, "not valid JSON: {error}"),
      CatalogError::Shape { entry, problem } => write!(f, "{entry}: {problem}"),
    }
  }
}

impl std::error::Error for CatalogError {}

fn shape(entry: &str, problem: &'static str) -> CatalogError {
  CatalogError::Shape {
    entry: entry.to_owned(),
    problem,
  }
}

fn json(text: &str) -> Result<Json, CatalogError> {
  serde_json::from_str(text.trim_start_matches('\u{FEFF}')).map_err(|error| CatalogError::Json(error.to_string()))
}

fn hash(text: &str) -> Option<u64> {
  u64::from_str_radix(text.strip_prefix("0x")?, 16).ok()
}

pub fn parse(text: &str) -> Result<Vec<Native>, CatalogError> {
  let root = json(text)?;
  let namespaces = root
    .as_object()
    .ok_or_else(|| shape("the catalog", "is not an object of namespaces"))?;
  let mut natives = Vec::new();
  for (namespace, records) in namespaces {
    let records = records
      .as_object()
      .ok_or_else(|| shape(namespace, "is not an object of natives"))?;
    for (key, record) in records {
      natives.push(native(namespace, key, record)?);
    }
  }
  Ok(natives)
}

fn native(namespace: &str, key: &str, record: &Json) -> Result<Native, CatalogError> {
  let fail = |problem| shape(key, problem);
  let text = |value: &Json, problem| value.as_str().map(str::to_owned).ok_or_else(|| fail(problem));
  let count = |value: &Json, problem| {
    value
      .as_u64()
      .and_then(|n| u32::try_from(n).ok())
      .ok_or_else(|| fail(problem))
  };
  // Evidence is a note on a value, absent where the catalog has none.
  let note = |value: Option<&Json>| value.and_then(Json::as_str).unwrap_or_default().to_owned();

  let vi = &record["vi"];
  let declared = record["params"].as_array().ok_or_else(|| fail("has no params array"))?;
  let cells = vi["cells"].as_array().ok_or_else(|| fail("has no vi.cells array"))?;
  if declared.len() != cells.len() {
    return Err(fail("names a different number of params than vi.cells counts"));
  }
  let evidence = vi["param_evidence"].as_array();
  let params = declared
    .iter()
    .zip(cells)
    .enumerate()
    .map(|(index, (param, cells))| {
      Ok(Value {
        name: text(&param["name"], "has a param without a name")?,
        ty: text(&param["type"], "has a param without a type")?,
        cells: count(cells, "has a vi.cells entry that is not a count")?,
        evidence: note(evidence.and_then(|evidence| evidence.get(index))),
      })
    })
    .collect::<Result<_, CatalogError>>()?;

  Ok(Native {
    hash: hash(key).ok_or_else(|| fail("is not keyed by a 0x hash"))?,
    namespace: namespace.to_owned(),
    name: text(&record["name"], "has no name")?,
    confidence: text(&vi["confidence"], "has no vi.confidence")?,
    params,
    ret: Value {
      name: String::new(),
      ty: text(&record["return_type"], "has no return_type")?,
      cells: count(&vi["retc"], "has no vi.retc count")?,
      evidence: note(vi.get("return_evidence")),
    },
  })
}

pub fn parse_patches(text: &str) -> Result<Patches, CatalogError> {
  let root = json(text)?;
  let natives = root["natives"]
    .as_object()
    .ok_or_else(|| shape("the patches", "have no natives object"))?;
  let mut patches = Patches::new();
  for (key, native) in natives {
    let fail = |problem| shape(key, problem);
    let parameters = native["parameters"]
      .as_object()
      .ok_or_else(|| fail("has no parameters object"))?;
    let entry = patches
      .entry(hash(key).ok_or_else(|| fail("is not keyed by a 0x hash"))?)
      .or_default();
    for (name, parameter) in parameters {
      entry.insert(
        name.clone(),
        patch(parameter).ok_or_else(|| fail("has a patch the generator does not know"))?,
      );
    }
  }
  Ok(patches)
}

fn patch(parameter: &Json) -> Option<Patch> {
  if parameter["vmString"].as_str() == Some("inline") {
    return Some(Patch::Text);
  }
  if let Some(ty) = parameter["type"].as_str() {
    let pointer = parameter.get("ref").is_some() || parameter.get("direction").is_some();
    return (!pointer).then(|| Patch::Value {
      ty: ty.to_owned(),
      name: parameter["name"].as_str().map(str::to_owned),
    });
  }
  let pointee = match parameter["ref"].as_str()? {
    "Vector3Ref" => Pointee::Vector3,
    "Float32Ref" => Pointee::Float,
    "Int32Ref" => Pointee::Int,
    "Bool32Ref" => Pointee::Bool32,
    "Bool8Ref" => Pointee::Bool8,
    "Hash32Ref" => Pointee::Hash32,
    "Hash64Ref" => Pointee::Hash64,
    _ => return None,
  };
  let inout = match parameter["direction"].as_str()? {
    "out" => false,
    "inout" => true,
    _ => return None,
  };
  Some(Patch::Out { pointee, inout })
}
