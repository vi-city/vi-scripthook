//! The search of a text, or of a pattern, in the text of files: where each match is, and the line around it cut
//! short for showing.

use std::fmt;

use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};

/// A line is shown from at most this far before its match, and to at most this far after it, in characters.
const SHOWN_BEFORE: usize = 60;
const SHOWN_AFTER: usize = 140;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Query {
  pub text: String,
  /// Whether `a` is other than `A`.
  pub case: bool,
  /// Whether only whole words are matches: `get` in `get()` and not in `target`.
  pub word: bool,
  /// Whether `text` is a regular expression, and not what is looked for letter by letter.
  pub pattern: bool,
}

/// One match, in a line of a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Match {
  /// Counted from one.
  pub line: u32,
  /// Where in the line it begins and how long it is, as an editor counts: from one, in UTF-16 units.
  pub column: u32,
  pub length: u32,
  /// The line around the match, without the space it begins with, cut where it is long.
  pub before: String,
  pub found: String,
  pub after: String,
}

/// The pattern is none the search reads.
#[derive(Debug)]
pub struct NotAPattern(regex::Error);

impl fmt::Display for NotAPattern {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    // The library's own words span lines and repeat the pattern: its last line says what is wrong.
    let said = self.0.to_string();
    let why = said.lines().last().unwrap_or(&said).trim_start_matches("error: ");
    write!(f, "not a pattern: {why}")
  }
}

impl std::error::Error for NotAPattern {}

/// What a query looks for, made once and asked of every file.
pub struct Finder(Regex);

impl Finder {
  /// `None` for a query with nothing to look for.
  pub fn new(query: &Query) -> Result<Option<Self>, NotAPattern> {
    if query.text.is_empty() {
      return Ok(None);
    }
    let sought = if query.pattern {
      query.text.clone()
    } else {
      regex::escape(&query.text)
    };
    let sought = if query.word {
      format!(r"\b(?:{sought})\b")
    } else {
      sought
    };
    let finder = RegexBuilder::new(&sought).case_insensitive(!query.case).build();
    finder.map(|finder| Some(Self(finder))).map_err(NotAPattern)
  }

  /// Every match in `text`, a line at a time, up to `most` of them. A pattern that matches nothing at all, as
  /// `a*` does between any two letters, has no match there.
  pub fn matches(&self, text: &str, most: usize) -> Vec<Match> {
    let lines = text.lines().enumerate();
    let found = lines.flat_map(|(at, line)| {
      let number = u32::try_from(at + 1).unwrap_or(u32::MAX);
      let matches = self.0.find_iter(line).filter(|found| !found.is_empty());
      matches.map(move |found| shown(number, line, found.start(), found.end()))
    });
    found.take(most).collect()
  }
}

fn shown(line: u32, text: &str, from: usize, to: usize) -> Match {
  let units = |part: &str| u32::try_from(part.encode_utf16().count()).unwrap_or(u32::MAX);
  let before = text[..from].trim_start();
  let cut = before.chars().count().saturating_sub(SHOWN_BEFORE);
  Match {
    line,
    column: units(&text[..from]) + 1,
    length: units(&text[from..to]),
    before: before.chars().skip(cut).collect(),
    found: text[from..to].to_owned(),
    after: text[to..].chars().take(SHOWN_AFTER).collect(),
  }
}
