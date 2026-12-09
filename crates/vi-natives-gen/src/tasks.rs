//! `native-tasks.tsv` of vi-decompiler: what the task of each async command is of.

use std::collections::HashMap;

use crate::prototypes::{InputError, entry, hash};

/// The kinds of task the table may name, each with the variant of `vi_natives::signature::TaskOf` it is: how the
/// result of each is read is written there by hand.
pub const KINDS: [(&str, &str); 15] = [
  ("none", "Nothing"),
  ("bool", "Bool"),
  ("int", "Int"),
  ("ulong", "Ulong"),
  ("model", "Model"),
  ("switch_result", "SwitchResult"),
  ("outfit", "Outfit"),
  ("appearance", "Appearance"),
  ("ped", "Ped"),
  ("prop", "Prop"),
  ("vehicle", "Vehicle"),
  ("entity", "Entity"),
  ("vehicle_ratings", "VehicleRatings"),
  ("world_event_selection", "WorldEventSelectionResult"),
  ("respawn_data", "InitialRespawnData"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Task {
  /// Where among `KINDS` its kind is.
  pub kind: usize,
  /// The 64-bit hash of the name of the task's type. `None` for the VM's own `Task`, which has no result and is
  /// no type of a program.
  pub type_hash: Option<u64>,
}

impl Task {
  pub fn variant(self) -> &'static str {
    KINDS[self.kind].1
  }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
  pub hash: u64,
  pub command: String,
  pub task: Task,
}

/// The rows of the table: `hash<TAB>command<TAB>kind<TAB>task type<TAB>type hash`, and what follows is the
/// evidence, which is not read. A line that starts with `#` is a comment.
pub fn parse(text: &str) -> Result<Vec<Row>, InputError> {
  let mut rows: Vec<Row> = Vec::new();
  let mut types: HashMap<usize, Option<u64>> = HashMap::new();
  for row in text.trim_start_matches('\u{FEFF}').lines() {
    if row.trim().is_empty() || row.starts_with('#') {
      continue;
    }
    let mut fields = row.split('\t').map(str::trim);
    let key = fields.next().unwrap_or_default();
    let command = fields.next().filter(|command| !command.is_empty());
    let command = command.ok_or_else(|| entry(key, "has no command"))?;
    let named = fields.next().unwrap_or_default();
    let kind = KINDS.iter().position(|(kind, _)| *kind == named);
    let kind = kind.ok_or_else(|| entry(key, "is of a kind of task the generator does not know"))?;
    let type_hash = match fields.nth(1).unwrap_or_default() {
      "-" => None,
      text => Some(hash(text).ok_or_else(|| entry(key, "has a type hash that is not a 0x hash, nor `-`"))?),
    };
    if *types.entry(kind).or_insert(type_hash) != type_hash {
      return Err(entry(key, "gives its kind of task another type than a row before it"));
    }
    let hash = hash(key).ok_or_else(|| entry(key, "is not a 0x hash"))?;
    if rows.iter().any(|row| row.hash == hash) {
      return Err(entry(key, "is there twice"));
    }
    rows.push(Row {
      hash,
      command: command.to_owned(),
      task: Task { kind, type_hash },
    });
  }
  Ok(rows)
}
