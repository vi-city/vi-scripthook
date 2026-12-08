use vi_mcp::natives::{describe, search};

#[test]
fn a_search_finds_the_commands_whose_name_has_every_word_shortest_first() {
  let found = search("entity coords", None, None).expect("commands match");
  let first = found.lines().nth(2).expect("a first command");
  assert!(
    first.starts_with("GET_ENTITY_COORDS  [ENTITY, 0x6C660BB25792A0F9, catalog confidence: "),
    "{first}"
  );
  assert!(found.contains("\n  natives.getEntityCoords(entity: Entity | null, alive: boolean): Vector3\n"));
  assert!(found.contains("SET_ENTITY_COORDS"));
  assert!(!found.contains("GET_ENTITY_HEADING"));
}

#[test]
fn a_search_takes_a_script_s_name_for_a_command_too() {
  let found = search("getEntityCoords", None, None).expect("the command matches");
  assert!(found.starts_with("1 matching commands:"), "{found}");
  assert!(found.contains("GET_ENTITY_COORDS"));
}

#[test]
fn a_search_keeps_to_a_namespace_and_to_its_limit() {
  let clock = search("", Some("clock"), Some(3)).expect("the namespace has commands");
  assert!(clock.starts_with("3 of "), "{clock}");
  assert_eq!(clock.matches("[CLOCK, ").count(), 3);

  let elsewhere = search("get clock hours", Some("ENTITY"), None).expect_err("it is a command of CLOCK");
  assert!(elsewhere.contains("CLOCK"), "the namespaces are listed: {elsewhere}");
  assert!(search("  ", None, None).is_err());
}

#[test]
fn a_command_is_described_by_either_name_or_by_its_hash() {
  let by_name = describe(Some("get_entity_coords"), None).expect("the catalog's name");
  assert!(by_name.contains("in a script: natives.getEntityCoords(entity: Entity | null, alive: boolean): Vector3"));
  assert!(by_name.contains("namespace: ENTITY\nhash: 0x6C660BB25792A0F9\ncatalog confidence: "));
  assert!(by_name.contains("  entity: an entity\n  alive: BOOL\n"));
  assert!(by_name.contains("returns: Vector3"));

  assert_eq!(describe(Some("natives.getEntityCoords"), None), Ok(by_name.clone()));
  assert_eq!(describe(None, Some("0x6C660BB25792A0F9")), Ok(by_name.clone()));
  assert_eq!(describe(None, Some("6c660bb25792a0f9")), Ok(by_name));
}

#[test]
fn a_description_says_how_pointers_are_passed_and_returned() {
  let water = describe(Some("GET_WATER_HEIGHT"), None).expect("the command is there");
  assert!(water.contains("): [boolean, number]"), "{water}");
  assert!(water.contains("height: pointer to float, written by the command (checked)"));
  assert!(water.contains("gives an array"));

  let cover = describe(Some("TASK_ENTER_COVER"), None).expect("the command is there");
  assert!(
    cover.contains("natives.taskEnterCover cannot be called from a script"),
    "{cover}"
  );
}

#[test]
fn what_cannot_be_described_says_what_to_give() {
  assert!(describe(None, None).expect_err("nothing asked").contains("`name`"));
  assert!(
    describe(Some("GET_NOTHING"), None)
      .expect_err("no such command")
      .contains("search_natives")
  );
  assert!(describe(None, Some("zz")).expect_err("no hash").contains("hex"));
  assert!(
    describe(None, Some("0x1"))
      .expect_err("no such hash")
      .contains("0x0000000000000001")
  );
}
