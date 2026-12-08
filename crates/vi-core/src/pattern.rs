use std::fmt;

/// Bytes to look for, some of which may be anything: `41 56 ?? 57`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern {
  bytes: Vec<Option<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PatternError {
  /// A word that is neither two hex digits nor `??`.
  Word(String),
  /// No byte is known, so it would match anywhere.
  NoKnownByte,
}

impl fmt::Display for PatternError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      PatternError::Word(word) => write!(f, "`{word}` is not a byte of a pattern"),
      PatternError::NoKnownByte => f.write_str("a pattern needs at least one byte that is not `??`"),
    }
  }
}

impl std::error::Error for PatternError {}

impl Pattern {
  pub fn parse(text: &str) -> Result<Self, PatternError> {
    let bytes = text
      .split_whitespace()
      .map(|word| match word {
        "??" | "?" => Ok(None),
        _ if word.len() == 2 => u8::from_str_radix(word, 16)
          .map(Some)
          .map_err(|_| PatternError::Word(word.to_owned())),
        _ => Err(PatternError::Word(word.to_owned())),
      })
      .collect::<Result<Vec<_>, _>>()?;
    if bytes.iter().all(Option::is_none) {
      return Err(PatternError::NoKnownByte);
    }
    Ok(Self { bytes })
  }

  pub fn len(&self) -> usize {
    self.bytes.len()
  }

  pub fn is_empty(&self) -> bool {
    self.bytes.is_empty()
  }

  /// Whether the pattern is at the start of `bytes`.
  pub fn matches(&self, bytes: &[u8]) -> bool {
    bytes.len() >= self.bytes.len()
      && self
        .bytes
        .iter()
        .zip(bytes)
        .all(|(wanted, &byte)| wanted.is_none_or(|wanted| wanted == byte))
  }

  /// Every offset in `haystack` where the pattern starts, in order.
  pub fn find_all<'a>(&'a self, haystack: &'a [u8]) -> impl Iterator<Item = usize> + 'a {
    // Candidates are found by one known byte, and only they are compared in full.
    let (anchor, value) = self
      .bytes
      .iter()
      .enumerate()
      .find_map(|(index, byte)| byte.map(|byte| (index, byte)))
      .expect("a parsed pattern has a known byte");
    let last_start = haystack.len().checked_sub(self.bytes.len());
    haystack
      .iter()
      .enumerate()
      .skip(anchor)
      .filter(move |&(_, &byte)| byte == value)
      .map(move |(at, _)| at - anchor)
      .take_while(move |&start| last_start.is_some_and(|last| start <= last))
      .filter(move |&start| self.matches(&haystack[start..]))
  }
}
