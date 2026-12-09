use std::collections::HashSet;

const KEYWORDS: &[&str] = &[
  "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "crate", "do", "dyn", "else",
  "enum", "extern", "false", "final", "fn", "for", "gen", "if", "impl", "in", "let", "loop", "macro", "match", "mod",
  "move", "mut", "override", "priv", "pub", "ref", "return", "self", "static", "struct", "super", "trait", "true",
  "try", "type", "typeof", "unsafe", "unsized", "use", "virtual", "where", "while", "yield", "union",
];

fn snake_case(name: &str) -> String {
  // Capitals mark words only in a name that has small letters too: `3D` in `FOR_3D_COORD` is one word.
  let mixed_case = name.contains(|character: char| character.is_ascii_lowercase());
  let mut snake = String::with_capacity(name.len() + 4);
  let mut previous = '_';
  for character in name.chars() {
    if !character.is_ascii_alphanumeric() {
      previous = '_';
      continue;
    }
    let capital_starts_word = mixed_case && character.is_ascii_uppercase() && !previous.is_ascii_uppercase();
    let starts_word = previous == '_' || capital_starts_word;
    if starts_word && !snake.is_empty() {
      snake.push('_');
    }
    snake.push(character.to_ascii_lowercase());
    previous = character;
  }
  snake
}

fn identifier(name: &str, fallback: &str) -> String {
  let mut identifier = snake_case(name);
  if identifier.is_empty() {
    identifier = fallback.to_owned();
  }
  if identifier.starts_with(|first: char| first.is_ascii_digit()) {
    identifier.insert_str(0, "n_");
  }
  if KEYWORDS.contains(&identifier.as_str()) {
    identifier.push('_');
  }
  identifier
}

pub fn function(command: &str) -> String {
  identifier(command, "command")
}

pub fn module(namespace: &str) -> String {
  identifier(namespace, "commands")
}

pub fn parameters<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<String> {
  let mut taken = HashSet::new();
  names
    .into_iter()
    .enumerate()
    .map(|(index, name)| {
      let mut parameter = identifier(name, &format!("p{index}"));
      // Two parameters of one name: the later one takes its position along.
      if !taken.insert(parameter.clone()) {
        parameter = format!("{parameter}_{index}");
        taken.insert(parameter.clone());
      }
      parameter
    })
    .collect()
}

/// The Rust type for a type of the prototypes: `inventoryId` is `InventoryId`.
pub fn type_name(ty: &str) -> String {
  let mut characters = ty.chars();
  characters
    .next()
    .map(|first| first.to_ascii_uppercase())
    .into_iter()
    .chain(characters)
    .collect()
}

/// The parameters as the prototypes name them, for the table of signatures. Two of one name: the later one takes
/// its position along.
pub fn labels<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<String> {
  let mut taken = HashSet::new();
  names
    .into_iter()
    .enumerate()
    .map(|(index, name)| {
      let label = if name.is_empty() {
        format!("p{index}")
      } else {
        name.to_owned()
      };
      if taken.insert(label.clone()) {
        label
      } else {
        format!("{label}{index}")
      }
    })
    .collect()
}
