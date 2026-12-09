use vi_desktop::search::{Finder, Match, Query};

fn query(text: &str) -> Query {
  Query {
    text: text.to_owned(),
    case: false,
    word: false,
    pattern: false,
  }
}

fn finder(query: &Query) -> Finder {
  Finder::new(query)
    .expect("something the search reads")
    .expect("something to look for")
}

/// Where each match is: its line, its column and its length.
fn places(query: &Query, text: &str) -> Vec<(u32, u32, u32)> {
  let found = finder(query).matches(text, 100);
  found
    .iter()
    .map(|found| (found.line, found.column, found.length))
    .collect()
}

#[test]
fn a_text_is_found_letter_by_letter_in_any_case_unless_the_case_is_asked_for() {
  let text = "const at = natives.getEntityCoords(ped);\n  // GETENTITY, and a.b too\nnothing here";
  assert_eq!(places(&query("getEntity"), text), [(1, 20, 9), (2, 6, 9)]);
  let cased = Query {
    case: true,
    ..query("getEntity")
  };
  assert_eq!(places(&cased, text), [(1, 20, 9)]);
  assert_eq!(
    places(&query("a.b"), text),
    [(2, 21, 3)],
    "a dot is a dot, not any letter"
  );
  assert!(Finder::new(&query("")).expect("nothing wrong with it").is_none());
}

#[test]
fn a_whole_word_is_not_found_inside_another_and_a_pattern_is_read_as_one() {
  let text = "let ped = target.ped; pedestrian(ped)";
  let word = Query {
    word: true,
    ..query("ped")
  };
  assert_eq!(places(&word, text), [(1, 5, 3), (1, 18, 3), (1, 34, 3)]);
  assert_eq!(places(&query("ped"), text).len(), 4);

  let pattern = Query {
    pattern: true,
    ..query(r"ped\w+")
  };
  assert_eq!(places(&pattern, text), [(1, 23, 10)]);
  let nothing = Query {
    pattern: true,
    ..query("x*")
  };
  assert_eq!(places(&nothing, text), [], "a match of no letters is none");
  let broken = Query {
    pattern: true,
    ..query("ped(")
  };
  let said = Finder::new(&broken).err().expect("no pattern").to_string();
  assert!(said.starts_with("not a pattern: "), "{said}");
}

#[test]
fn a_match_is_placed_as_an_editor_counts_and_shown_with_its_line_cut_short() {
  // Each letter of the word before is one unit to an editor and two bytes here; the face is two units and four.
  let text = "  привіт 🙂 wait(0);";
  let found = finder(&query("wait")).matches(text, 100);
  let expected = Match {
    line: 1,
    column: 13,
    length: 4,
    before: "привіт 🙂 ".to_owned(),
    found: "wait".to_owned(),
    after: "(0);".to_owned(),
  };
  assert_eq!(found, [expected]);

  let long = format!("{}needle{}", "a".repeat(500), "b".repeat(500));
  let found = finder(&query("needle")).matches(&long, 100);
  assert_eq!(
    (found[0].column, found[0].before.len(), found[0].after.len()),
    (501, 60, 140)
  );
  assert_eq!(finder(&query("a")).matches(&long, 7).len(), 7, "no more than asked for");
}
