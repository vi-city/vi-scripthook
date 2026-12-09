mod support;

use support::{file, generate, layouts, native, prototypes, taken};
use vi_natives_gen::{
  GenerateError,
  kind::{self, Access, KindError, Param, Plain, Problem, Ret},
  layout::{LayoutError, Layouts},
  names,
  prototypes::{Direction, InputError, parse_names},
};

#[test]
fn a_command_becomes_an_unsafe_function_in_the_file_of_its_first_letter() {
  let coords = native(
    Some("GET_ENTITY_COORDS"),
    &["entity: entity", "reservedFlag: bool"],
    "vector3",
  );
  let hours = native(Some("SET_CLOCK_HOURS"), &["hours: int32"], "void");
  let names = "# hash, name, confidence\n0x6C660BB25792A0F9\tGET_ENTITY_COORDS\t99\n";
  let files = generate(
    &prototypes(&[("0x6C660BB25792A0F9", coords), ("0x0000000000000002", hours)]),
    Some(names),
    None,
  )
  .expect("the prototypes are valid");
  assert_eq!(
    files.iter().map(|file| file.name.as_str()).collect::<Vec<_>>(),
    ["g.rs", "s.rs", "types.rs", "mod.rs"]
  );
  let (source, index) = (file(&files, "g.rs"), file(&files, "mod.rs"));

  assert!(index.contains("mod g;\nmod s;\npub mod types;"));
  assert!(index.contains("pub mod commands {\n  pub use super::g::*;\n  pub use super::s::*;\n}"));
  assert!(index.contains("#![allow(unsafe_code)]"));
  assert!(
    source.contains("/// `GET_ENTITY_COORDS` (`0x6C660BB25792A0F9`), name confidence 99 of 100. What it gives.\n")
  );
  assert!(source.contains(
    "pub unsafe fn get_entity_coords(entity: crate::types::Entity, reserved_flag: bool) -> crate::Vector3 {"
  ));
  assert!(source.contains("let mut __args = [entity.0[0], entity.0[1], u64::from(reserved_flag)];"));
  assert!(source.contains("unsafe { crate::invoke(0x6C660BB25792A0F9, &mut __args, &mut __ret) };"));
  assert!(index.contains(concat!(
    r#"NativeInfo { name: "GET_ENTITY_COORDS", aliases: &[], hash: 0x6C660BB25792A0F9, confidence: Some(99), "#,
    r#"comment: "What it gives.", params: &[X::new("entity", P::Value(V::Opaque { name: "entity", cells: 2 })), "#,
    r#"X::new("reservedFlag", P::Value(V::Bool))], ret: Some(V::Vector3), task: None }"#
  )));
  // A name the table does not score has no confidence.
  assert!(file(&files, "s.rs").contains("/// `SET_CLOCK_HOURS` (`0x0000000000000002`). What it gives.\n"));
  assert!(index.contains(r#"name: "SET_CLOCK_HOURS", aliases: &[], hash: 0x0000000000000002, confidence: None,"#));
}

#[test]
fn an_async_command_takes_a_token_of_the_wrappers_own_type() {
  let wait = native(
    Some("WAIT_ASYNC"),
    &[
      "cancellationToken: managedCancellationToken?",
      "taskTypeIndex: typeIndex",
    ],
    "managedTask",
  );
  let files = generate(&prototypes(&[("0x0000000000000003", wait)]), None, None).expect("the prototypes are valid");
  let source = file(&files, "w.rs");

  assert!(source.contains(
    "pub unsafe fn wait_async(cancellation_token: crate::CancellationToken<'_>, task_type_index: i32) -> \
     crate::types::ManagedTask {"
  ));
  assert!(source.contains("let mut __args = [cancellation_token.cell(), i64::from(task_type_index) as u64];"));
  assert!(file(&files, "mod.rs").contains(r#"X::nullable("cancellationToken", P::Value(V::CancellationToken))"#));
  // The wrappers only carry no type for it.
  assert!(!file(&files, "types.rs").contains("ManagedCancellationToken"));

  let layouts = layouts();
  assert_eq!(
    kind::param(&layouts, &taken("cancellationToken: managedCancellationToken"), &[]),
    Ok(Param::Plain(Plain::CancellationToken))
  );
  // A token is taken, and never returned.
  assert_eq!(
    kind::ret(&layouts, "managedCancellationToken").map_err(|error| error.problem),
    Err(Problem::TakenOnly)
  );
}

#[test]
fn a_command_known_only_by_its_hash_is_the_function_of_that_hash() {
  let files = generate(
    &prototypes(&[("0x0207ADBAA8BE3B91", native(None, &["p0: cell"], "void"))]),
    None,
    None,
  )
  .expect("the prototypes are valid");
  let source = file(&files, "unnamed.rs");

  assert!(source.contains("/// `0x0207ADBAA8BE3B91`, known only by its hash. What it gives.\n"));
  assert!(source.contains("pub unsafe fn _0x0207adbaa8be3b91(p0: u64) {"));
  assert!(file(&files, "mod.rs").contains(r#"name: "_0x0207ADBAA8BE3B91", aliases: &[], hash: 0x0207ADBAA8BE3B91"#));
}

#[test]
fn the_name_table_is_the_later_word_on_a_name() {
  let files = generate(
    &prototypes(&[("0x0000000000000001", native(Some("OLD_NAME"), &[], "void"))]),
    Some("0x0000000000000001\tBETTER_NAME\n"),
    None,
  )
  .expect("the inputs are valid");
  assert!(file(&files, "b.rs").contains("pub unsafe fn better_name() {"));

  assert_eq!(
    generate(
      &prototypes(&[("0x0000000000000001", native(None, &[], "void"))]),
      Some("0x0000000000000009\tNOWHERE\t90\n"),
      None,
    ),
    Err(GenerateError::NoPrototype {
      hash: 9,
      name: "NOWHERE".to_owned(),
    })
  );
}

#[test]
fn every_type_of_the_table_that_is_only_carried_gets_a_type() {
  let files = generate(&prototypes(&[]), None, None).expect("no prototypes is valid");
  let types = file(&files, "types.rs");

  assert!(types.contains("crate::handles::opaque_types! {\n"));
  assert!(types.contains("  Ped: 2,\n"));
  assert!(types.contains("  InventoryId: 1,\n"));
  assert!(types.contains("  EnterCoverParameters: 16,\n"));
  // What the wrappers pass as a value of Rust's own is no type of theirs.
  for passed in [
    "Bool",
    "Int32",
    "Vector3",
    "Quaternion",
    "VmString",
    "PlayerIndex",
    "Void",
  ] {
    assert!(!types.contains(&format!("  {passed}: ")), "{passed}");
  }
}

#[test]
fn a_value_is_written_through_a_reference_of_the_size_the_table_gives() {
  let dimensions = native(
    Some("GET_MODEL_DIMENSIONS"),
    &[
      "modelKey: hash64",
      "minimum: out vector3",
      "visible: inout bool",
      "count: out int32",
    ],
    "void",
  );
  let files =
    generate(&prototypes(&[("0x2FAB58182347222A", dimensions)]), None, None).expect("the prototypes are valid");
  let source = file(&files, "g.rs");

  assert!(source.contains(
    "pub unsafe fn get_model_dimensions(model_key: u64, minimum: &mut crate::Vector3, visible: &mut bool, count: &mut \
     i32) {"
  ));
  // The handler writes into the caller's own vector and number. A `bool` is the one value that goes through a
  // temporary: the byte a handler writes must not land in one.
  assert!(source.contains("let mut __p2: u8 = u8::from(*visible);"));
  assert!(source.contains(concat!(
    "let mut __args = [model_key, ::core::ptr::from_mut(minimum) as u64, &raw mut __p2 as u64, ",
    "::core::ptr::from_mut(count) as u64];"
  )));
  assert!(!source.contains("__p1"));
  assert!(source.contains("*visible = __p2 != 0;"));
  assert!(file(&files, "mod.rs").contains(concat!(
    r#"X::new("minimum", P::Reference { pointee: V::Vector3, bytes: 16, access: A::Out }), "#,
    r#"X::new("visible", P::Reference { pointee: V::Bool, bytes: 1, access: A::InOut }), "#,
    r#"X::new("count", P::Reference { pointee: V::Int { bits: 32, signed: true }, bytes: 4, access: A::Out })"#
  )));
}

#[test]
fn what_may_be_zero_is_an_option() {
  let remove = native(
    Some("REMOVE_WEAPON"),
    &[
      "label: vmString?",
      "weapon: in weaponGuid?",
      "record: out lookupRecordHeader",
    ],
    "int32",
  );
  let files = generate(&prototypes(&[("0x0000000000000003", remove)]), None, None).expect("the prototypes are valid");
  let source = file(&files, "r.rs");

  assert!(source.contains("label: Option<&::core::ffi::CStr>,"));
  assert!(source.contains("weapon: Option<&crate::types::WeaponGuid>,"));
  assert!(source.contains("record: &mut crate::types::LookupRecordHeader) -> i32 {"));
  assert!(source.contains("let __p0 = label.map(crate::VmString::new);"));
  assert!(source.contains("__p0.as_ref().map_or(0, crate::VmString::as_cell),"));
  assert!(source.contains("weapon.map_or(0, |value| value.0.as_ptr() as u64),"));
  // The handler may write fewer bytes than the value's cells hold.
  assert!(source.contains("record.0 = [0; 2];"));
  assert!(file(&files, "mod.rs").contains(r#"X::nullable("label", P::Text), X::nullable("weapon", P::Reference {"#));
}

#[test]
fn a_type_the_table_does_not_have_stops_the_generation() {
  let error = |parameters: &[&str], result: &str| {
    generate(
      &prototypes(&[("0x0000000000000001", native(Some("DO_IT"), parameters, result))]),
      None,
      None,
    )
    .expect_err("the generator cannot pass it")
  };
  let kind = |ty: &str, problem| GenerateError::Kind {
    command: "DO_IT".to_owned(),
    error: KindError {
      ty: ty.to_owned(),
      problem,
    },
  };

  assert_eq!(
    error(&["value: brandNewRecord"], "void"),
    kind("brandNewRecord", Problem::Unknown)
  );
  assert_eq!(error(&[], "brandNewRecord"), kind("brandNewRecord", Problem::Unknown));
  assert_eq!(error(&["nothing: void"], "void"), kind("void", Problem::NoValue));
  assert_eq!(
    error(&["rotation: out quaternion"], "void"),
    kind("quaternion", Problem::Reference)
  );
  assert_eq!(
    error(&["visible: out bool?"], "void"),
    kind("bool", Problem::NullableReference)
  );
  assert_eq!(
    error(&["value: brandNewRecord"], "void").to_string(),
    "DO_IT: the generator's table (types.tsv) does not have the type `brandNewRecord`"
  );
}

#[test]
fn two_commands_under_one_function_name_stop_the_generation() {
  let both = prototypes(&[
    ("0x0000000000000001", native(Some("GET_PED"), &[], "void")),
    ("0x0000000000000002", native(Some("_GET_PED"), &[], "void")),
  ]);
  assert_eq!(
    generate(&both, None, None),
    Err(GenerateError::SameName {
      function: "get_ped".to_owned(),
    })
  );
}

#[test]
fn inputs_that_are_not_shaped_as_expected_are_refused() {
  assert!(matches!(
    generate("[]", None, None),
    Err(GenerateError::Prototypes(InputError::Json(_)))
  ));
  assert_eq!(
    generate(&prototypes(&[("PLAYER", native(None, &[], "void"))]), None, None),
    Err(GenerateError::Prototypes(InputError::Entry {
      entry: "PLAYER".to_owned(),
      problem: "is not keyed by a 0x hash",
    }))
  );
  let names = |text| parse_names(text).expect_err("the table is not valid");
  assert_eq!(
    names("0x01\tGET_PED\t101\n"),
    InputError::Entry {
      entry: "0x01".to_owned(),
      problem: "has a confidence that is not a number from 0 to 100",
    }
  );
  assert_eq!(
    names("0x01\tGET_PED\t90\n0x01\tGET_PED_AGAIN\t90\n"),
    InputError::Entry {
      entry: "0x01".to_owned(),
      problem: "is named twice",
    }
  );
  assert_eq!(
    Layouts::parse("ped\t2\t16\nwide\t1\t16\n").err(),
    Some(LayoutError {
      line: 2,
      problem: "has more bytes behind a reference than its cells hold",
    })
  );
}

#[test]
fn a_type_is_passed_as_the_table_and_its_name_say() {
  let layouts = layouts();
  let param = |text: &str| kind::param(&layouts, &taken(text), &[]);
  let opaque = |name, cells| Plain::Opaque { name, cells };

  assert_eq!(
    param("value: uint8"),
    Ok(Param::Plain(Plain::Int { bits: 8, signed: false }))
  );
  assert_eq!(
    param("value: int64"),
    Ok(Param::Plain(Plain::Int { bits: 64, signed: true }))
  );
  assert_eq!(param("value: hash64"), Ok(Param::Plain(Plain::Hash { wide: true })));
  assert_eq!(param("value: bool32"), Ok(Param::Plain(Plain::Bool)));
  assert_eq!(param("value: quaternion"), Ok(Param::Plain(Plain::Vector4)));
  assert_eq!(param("value: vector2"), Ok(Param::Plain(Plain::Vector2)));
  // A number scripts count with, though it has a name of its own.
  assert_eq!(
    param("player: playerIndex"),
    Ok(Param::Plain(Plain::Int { bits: 32, signed: true }))
  );
  assert_eq!(param("ped: ped"), Ok(Param::Plain(opaque("ped", 2))));
  assert_eq!(
    param("callback: managedDelegate"),
    Ok(Param::Plain(opaque("managedDelegate", 1)))
  );
  assert_eq!(param("text: vmString"), Ok(Param::Text));
  assert_eq!(param("text: cString"), Ok(Param::Pointer { constant: true }));
  assert_eq!(param("data: nativeDataPointer"), Ok(Param::Pointer { constant: false }));

  let reference = |pointee, bytes, access| Ok(Param::Reference { pointee, bytes, access });
  assert_eq!(param("value: out bool"), reference(Plain::Bool, 1, Access::Out));
  assert_eq!(param("value: inout bool32"), reference(Plain::Bool, 4, Access::InOut));
  assert_eq!(param("blip: out blip"), reference(opaque("blip", 1), 4, Access::Out));
  assert_eq!(
    param("array: out managedArray"),
    reference(opaque("managedArray", 1), 8, Access::Out)
  );
  assert_eq!(
    param("record: in lookupRecordHeader"),
    reference(opaque("lookupRecordHeader", 2), 12, Access::In)
  );
  // Nothing can be put behind an address whose size nobody knows.
  assert_eq!(
    param("data: in nativeDataPointer"),
    Ok(Param::Pointer { constant: true })
  );
  assert_eq!(param("value: out cell"), Ok(Param::Pointer { constant: false }));
  assert_eq!(taken("value: inout cell").direction, Some(Direction::InOut));

  assert_eq!(kind::ret(&layouts, "void"), Ok(Ret::Void));
  assert_eq!(kind::ret(&layouts, "ped"), Ok(Ret::Plain(opaque("ped", 2))));
  // An address: the wrappers do not read what it points at.
  assert_eq!(kind::ret(&layouts, "vmString"), Ok(Ret::Plain(Plain::Raw)));
  assert_eq!(kind::ret(&layouts, "nativeDataPointer"), Ok(Ret::Plain(Plain::Raw)));
}

#[test]
fn animation_data_is_a_single_managed_object_cell() {
  let layouts = layouts();
  let animation = layouts.get("animationData").expect("the known object layout");
  assert_eq!(animation.cells, 1);
  assert_eq!(animation.reference_bytes, None);
  assert_eq!(animation.managed_payload_bytes, Some(144));
  assert_eq!(
    kind::param(&layouts, &taken("data: animationData"), &[]),
    Ok(Param::AnimationData)
  );
  assert!(kind::param(&layouts, &taken("data: out animationData"), &[]).is_err());
  assert!(Layouts::parse("animationData\t2\t-\tmanaged:144\n").is_err());
}

#[test]
fn names_are_rust_identifiers() {
  assert_eq!(names::function("GET_ENTITY_COORDS"), "get_entity_coords");
  assert_eq!(names::function("_GET_PED"), "get_ped");
  assert_eq!(names::function("3D_COORD"), "n_3d_coord");
  assert_eq!(names::type_name("inventoryId"), "InventoryId");
  assert_eq!(
    names::parameters(["type", "reservedFlag", "reservedFlag", ""]),
    ["type_", "reserved_flag", "reserved_flag_2", "p3"]
  );
  assert_eq!(
    names::labels(["type", "reservedFlag", "reservedFlag", ""]),
    ["type", "reservedFlag", "reservedFlag2", "p3"]
  );
}
