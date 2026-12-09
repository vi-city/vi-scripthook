use vi_mcp::natives::{describe, search};

#[test]
fn a_search_finds_the_commands_whose_name_has_every_word_shortest_first() {
  let found = search("entity coords", None).expect("commands match");
  let first = found.lines().nth(2).expect("a first command");
  assert!(
    first.starts_with("GET_ENTITY_COORDS  [0x6C660BB25792A0F9, name confidence: "),
    "{first}"
  );
  assert!(found.contains("\n  natives.getEntityCoords(entity: Entity | null, reservedFlag: boolean): Vector3\n"));
  // What the command does comes with it.
  assert!(found.contains("\n  Returns the entity"), "{found}");
  assert!(found.contains("SET_ENTITY_COORDS"));
  assert!(!found.contains("GET_ENTITY_HEADING"));
}

#[test]
fn a_search_takes_a_script_s_name_for_a_command_too() {
  let found = search("getEntityCoords", None).expect("the command matches");
  assert!(found.starts_with("1 matching commands:"), "{found}");
  assert!(found.contains("GET_ENTITY_COORDS"));
}

#[test]
fn a_command_is_found_and_described_by_the_name_gta_v_has_for_it() {
  for query in ["PLAYER_PED_ID", "player ped id", "playerPedId"] {
    let found = search(query, None).expect("the alias matches");
    assert!(found.contains("GET_LOCAL_PLAYER_PED  ["), "{query}: {found}");
    assert!(found.contains("  also called: PLAYER_PED_ID"), "{query}: {found}");
  }
  let described = describe(Some("PLAYER_PED_ID"), None).expect("the alias names the command");
  assert!(described.starts_with("GET_LOCAL_PLAYER_PED"), "{described}");
  assert!(described.contains("also called: PLAYER_PED_ID (the same command"));
  assert_eq!(describe(Some("natives.playerPedId"), None), Ok(described));
}

#[test]
fn a_search_keeps_to_its_limit_and_needs_words() {
  let clock = search("clock", Some(3)).expect("commands match");
  assert!(clock.starts_with("3 of "), "{clock}");
  assert_eq!(clock.matches("  natives.").count(), 3);

  assert!(search("  ", None).is_err());
  assert!(
    search("no such command anywhere", None)
      .expect_err("nothing matches")
      .contains("fewer")
  );
}

#[test]
fn a_command_is_described_by_either_name_or_by_its_hash() {
  let by_name = describe(Some("get_entity_coords"), None).expect("the command's name");
  assert!(
    by_name.contains("in a script: natives.getEntityCoords(entity: Entity | null, reservedFlag: boolean): Vector3")
  );
  assert!(by_name.contains("GET_ENTITY_COORDS\nhash: 0x6C660BB25792A0F9\nname confidence: "));
  assert!(by_name.contains("\nwhat it does: Returns the entity"));
  assert!(by_name.contains("  entity: entity, 2 cell(s) a script only carries\n  reservedFlag: bool\n"));
  assert!(by_name.contains("returns: vector3"));
  // Only the types this command names are told.
  assert!(by_name.contains("type Entity = string & GameType<"));
  assert!(!by_name.contains("type Ped "));

  assert_eq!(describe(Some("natives.getEntityCoords"), None), Ok(by_name.clone()));
  assert_eq!(describe(None, Some("0x6C660BB25792A0F9")), Ok(by_name.clone()));
  assert_eq!(describe(None, Some("6c660bb25792a0f9")), Ok(by_name));
}

#[test]
fn a_description_says_how_references_are_passed_and_returned() {
  let water = describe(Some("GET_WATER_HEIGHT"), None).expect("the command is there");
  assert!(water.contains("): [boolean, number]"), "{water}");
  assert!(water.contains("height: reference to float, written by the command: a script passes nothing for it"));
  assert!(water.contains("gives an array"));

  let key = describe(Some("GET_HASH_KEY"), None).expect("the command is there");
  assert!(key.contains("  text: a string; may be null\n"), "{key}");
  assert!(!key.contains("gives an array"));

  let hour = describe(Some("SET_HOUR_IN_EPOCH_SECONDS"), None).expect("the command is there");
  assert!(hour.contains("hour: number): number\n"), "{hour}");
  assert!(hour.contains("gives what the command writes through its reference"));
  assert!(!hour.contains("gives an array"));

  let raw = describe(Some("APPLY_SCRIPT_CONTEXT_SLOT_PARAMETERS"), None).expect("the command is there");
  assert!(
    raw.contains("natives.applyScriptContextSlotParameters cannot be called from a script"),
    "{raw}"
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

#[test]
fn an_async_command_is_described_in_both_its_forms_and_found_by_either_name() {
  let wait = describe(Some("waitForClockDelayAsync_raw"), None).expect("the command is there");
  assert!(
    wait.contains(
      "natives.waitForClockDelayAsync(clockMode: number, delayMilliseconds: number, signal?: AbortSignal | null): \
       Promise<void>"
    ),
    "{wait}"
  );
  assert!(
    wait.contains("natives.waitForClockDelayAsync_raw(clockMode: number, delayMilliseconds: number, "),
    "{wait}"
  );
  assert_eq!(describe(Some("WAIT_FOR_CLOCK_DELAY_ASYNC"), None).as_ref(), Ok(&wait));
}
