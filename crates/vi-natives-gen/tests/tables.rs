//! The tables beside the prototypes: the other names a command is known by, and the types that extend another.

mod support;

use support::{file, generate, layouts, native, prototypes};
use vi_natives_gen::{
  GenerateError, Inputs,
  family::{Families, FamilyError},
  prototypes::InputError,
};

#[test]
fn a_command_carries_the_other_names_it_is_known_by() {
  let ped = native(Some("GET_LOCAL_PLAYER_PED"), &[], "ped");
  let aliases = "# hash, alias, confidence, source\n\
                 0x6471F11FF69D8A77\tPLAYER_PED_ID\t95\tgta5\n\
                 0x6471F11FF69D8A77\tVI_GET_LOCAL_PLAYER_PED\t100\tlegacy\n";
  let files = generate(&prototypes(&[("0x6471F11FF69D8A77", ped)]), None, Some(aliases)).expect("the inputs are valid");

  assert!(file(&files, "mod.rs").contains(concat!(
    r#"name: "GET_LOCAL_PLAYER_PED", aliases: &["PLAYER_PED_ID", "VI_GET_LOCAL_PLAYER_PED"], "#,
    r#"hash: 0x6471F11FF69D8A77"#
  )));
  assert!(file(&files, "g.rs").contains(
    "/// `GET_LOCAL_PLAYER_PED` (`0x6471F11FF69D8A77`). Also `PLAYER_PED_ID`, `VI_GET_LOCAL_PLAYER_PED`. What it gives.\n"
  ));

  // An alias is a function of its own, in the file of its own first letter, that calls the command's.
  assert_eq!(
    files.iter().map(|file| file.name.as_str()).collect::<Vec<_>>(),
    ["g.rs", "p.rs", "v.rs", "types.rs", "mod.rs"]
  );
  assert!(file(&files, "p.rs").contains(concat!(
    "#[deprecated(note = \"another name for `get_local_player_ped`: use that\")]\n#[inline]\n",
    "pub unsafe fn player_ped_id() -> crate::types::Ped {\n",
    "  // SAFETY: the caller's, by this function's contract.\n",
    "  unsafe { crate::commands::get_local_player_ped() }\n}\n"
  )));
  assert!(file(&files, "v.rs").contains("pub unsafe fn vi_get_local_player_ped() -> crate::types::Ped {"));
  assert!(file(&files, "mod.rs").contains("  pub use super::p::*;\n"));
}

#[test]
fn an_alias_passes_on_what_the_command_takes() {
  let weapon = native(
    Some("REMOVE_WEAPON"),
    &["ped: ped", "weapon: in weaponGuid?", "count: out int32"],
    "bool",
  );
  let aliases = "0x0000000000000003\tTAKE_WEAPON\t90\tgta5\n";
  let files =
    generate(&prototypes(&[("0x0000000000000003", weapon)]), None, Some(aliases)).expect("the inputs are valid");
  assert!(file(&files, "t.rs").contains(concat!(
    "pub unsafe fn take_weapon(ped: crate::types::Ped, weapon: Option<&crate::types::WeaponGuid>, ",
    "count: &mut i32) -> bool {\n",
    "  // SAFETY: the caller's, by this function's contract.\n",
    "  unsafe { crate::commands::remove_weapon(ped, weapon, count) }\n}\n"
  )));
}

#[test]
fn an_alias_that_is_another_commands_name_or_no_commands_stops_the_generation() {
  let both = prototypes(&[
    ("0x0000000000000001", native(Some("SET_ENTITY_COORDS"), &[], "void")),
    (
      "0x0000000000000002",
      native(Some("SET_ENTITY_COORDS_WITH_OPTIONS"), &[], "void"),
    ),
  ]);
  let same = |function: &str| {
    Err(GenerateError::SameName {
      function: function.to_owned(),
    })
  };
  // The name of another command, and the alias of another command.
  assert_eq!(
    generate(&both, None, Some("0x0000000000000002\tSET_ENTITY_COORDS\t90\tgta5\n")),
    same("set_entity_coords")
  );
  assert_eq!(
    generate(
      &both,
      None,
      Some("0x0000000000000001\tMOVE_ENTITY\t90\tgta5\n0x0000000000000002\tMOVE_ENTITY\t90\tgta5\n")
    ),
    same("move_entity")
  );
  assert_eq!(
    generate(&both, None, Some("0x0000000000000009\tNOWHERE\t90\tgta5\n")),
    Err(GenerateError::NoPrototype {
      hash: 9,
      name: "NOWHERE".to_owned(),
    })
  );
  assert_eq!(
    generate(&both, None, Some("0x0000000000000001\tMOVE_ENTITY\tsure\tgta5\n")),
    Err(GenerateError::Aliases(InputError::Entry {
      entry: "0x0000000000000001".to_owned(),
      problem: "has a confidence that is not a number from 0 to 100",
    }))
  );
}

#[test]
fn a_parameter_of_a_type_others_extend_takes_any_of_them() {
  let natives = prototypes(&[
    (
      "0x0000000000000001",
      native(
        Some("SET_ENTITY_INVINCIBLE"),
        &["entity: entity", "invincible: bool"],
        "void",
      ),
    ),
    (
      "0x0000000000000002",
      native(Some("GET_PED_GROUP"), &["ped: ped"], "pedGroup"),
    ),
  ]);
  let subtypes = "# type, extends\nped\tentity\nvehicle\tentity\n";
  let files = vi_natives_gen::generate(&Inputs {
    subtypes: Some(subtypes),
    ..Inputs::new(&natives)
  })
  .expect("the inputs are valid");

  let source = file(&files, "s.rs");
  assert!(
    source.contains("pub unsafe fn set_entity_invincible(entity: impl Into<crate::types::Entity>, invincible: bool) {")
  );
  assert!(source.contains("let __p0: crate::types::Entity = entity.into();"));
  assert!(source.contains("let mut __args = [__p0.0[0], __p0.0[1], u64::from(invincible)];"));
  // A type nothing extends is taken as itself, and what a command returns is never widened.
  assert!(
    file(&files, "g.rs").contains("pub unsafe fn get_ped_group(ped: crate::types::Ped) -> crate::types::PedGroup {")
  );
  assert!(file(&files, "types.rs").contains("\ncrate::handles::subtypes! {\n  Ped: Entity,\n  Vehicle: Entity,\n}\n"));
  assert!(file(&files, "mod.rs").contains(concat!(
    "pub static SUBTYPES: &[(&str, &str)] = &[\n",
    "  (\"ped\", \"entity\"),\n  (\"vehicle\", \"entity\"),\n];\n"
  )));

  // Without the table, no type is another.
  let files = generate(&natives, None, None).expect("the prototypes are valid");
  assert!(file(&files, "s.rs").contains("(entity: crate::types::Entity, invincible: bool) {"));
  assert!(!file(&files, "types.rs").contains("subtypes!"));
}

#[test]
fn a_type_is_every_type_up_its_chain() {
  let files = vi_natives_gen::generate(&Inputs {
    subtypes: Some("prop\tobject\nobject\tentity\n"),
    ..Inputs::new(&prototypes(&[]))
  })
  .expect("the inputs are valid");
  assert!(
    file(&files, "types.rs")
      .contains("crate::handles::subtypes! {\n  Object: Entity,\n  Prop: Object,\n  Prop: Entity,\n}\n")
  );

  let layouts = layouts();
  let pairs = |rows: &[(&str, &str)]| -> Vec<(String, String)> {
    rows
      .iter()
      .map(|(ty, extended)| ((*ty).to_owned(), (*extended).to_owned()))
      .collect()
  };
  let families = Families::new(&pairs(&[("prop", "object"), ("object", "entity")]), &layouts).expect("a chain");
  assert_eq!(families.ancestors("prop"), ["object", "entity"]);
  assert_eq!(families.ancestors("entity"), [""; 0]);
  assert!(families.is_extended("entity") && families.is_extended("object") && !families.is_extended("prop"));
}

#[test]
fn a_subtype_table_that_cannot_be_is_refused() {
  let layouts = layouts();
  let refused = |rows: &[(&str, &str)]| {
    let pairs: Vec<(String, String)> = rows
      .iter()
      .map(|(ty, extended)| ((*ty).to_owned(), (*extended).to_owned()))
      .collect();
    Families::new(&pairs, &layouts).err().expect("the table is not valid")
  };
  let error = |ty: &str, problem| FamilyError {
    ty: ty.to_owned(),
    problem,
  };
  assert_eq!(
    refused(&[("ped", "creature")]),
    error("creature", "is not in the generator's table")
  );
  assert_eq!(
    refused(&[("vector3", "entity")]),
    error(
      "vector3",
      "is passed as a value of its own, and cannot extend or be extended"
    )
  );
  assert_eq!(
    refused(&[("blip", "entity")]),
    error("blip", "is of another size than the type it extends")
  );
  assert_eq!(
    refused(&[("ped", "entity"), ("ped", "vehicle")]),
    error("ped", "extends two types")
  );
  assert_eq!(
    refused(&[("ped", "entity"), ("entity", "ped")]),
    error("entity", "extends itself")
  );
  assert_eq!(
    vi_natives_gen::generate(&Inputs {
      subtypes: Some("ped\n"),
      ..Inputs::new(&prototypes(&[]))
    }),
    Err(GenerateError::Subtypes(InputError::Entry {
      entry: "ped".to_owned(),
      problem: "does not say which type it extends",
    }))
  );
}
