use vi_natives_gen::{
  GenerateError, GeneratedFile,
  catalog::{CatalogError, Patch, Pointee, Value},
  generate,
  kind::{self, KindError, Param, Plain, Ret},
  names,
};

fn native(name: &str, params: &[(&str, &str, u32, &str)], ret: (&str, u32)) -> String {
  let list = |items: Vec<String>| items.join(", ");
  format!(
    r#"{{ "name": "{name}", "params": [{}], "return_type": "{}",
         "vi": {{ "cells": [{}], "retc": {}, "confidence": "guide", "param_evidence": [{}] }} }}"#,
    list(
      params
        .iter()
        .map(|(name, ty, ..)| format!(r#"{{ "type": "{ty}", "name": "{name}" }}"#))
        .collect()
    ),
    ret.0,
    list(params.iter().map(|(.., cells, _)| cells.to_string()).collect()),
    ret.1,
    list(params.iter().map(|(.., evidence)| format!(r#""{evidence}""#)).collect()),
  )
}

fn catalog(namespace: &str, natives: &[(&str, String)]) -> String {
  let natives: Vec<String> = natives
    .iter()
    .map(|(hash, native)| format!(r#""{hash}": {native}"#))
    .collect();
  format!(r#"{{ "{namespace}": {{ {} }} }}"#, natives.join(", "))
}

fn file<'a>(files: &'a [GeneratedFile], name: &str) -> &'a str {
  &files
    .iter()
    .find(|file| file.name == name)
    .expect("the file is generated")
    .source
}

fn value(ty: &str, cells: u32, evidence: &str) -> Value {
  Value {
    name: "value".to_owned(),
    ty: ty.to_owned(),
    cells,
    evidence: evidence.to_owned(),
  }
}

#[test]
fn a_command_becomes_an_unsafe_function_in_its_namespace_module() {
  let coords = native(
    "GET_ENTITY_COORDS",
    &[("entity", "Entity", 2, ""), ("alive", "BOOL", 1, "")],
    ("Vector3", 2),
  );
  let files = generate(&catalog("ENTITY", &[("0x6C660BB25792A0F9", coords)]), None)
    .expect("the catalog is valid")
    .files;
  assert_eq!(
    files.iter().map(|file| file.name.as_str()).collect::<Vec<_>>(),
    ["entity.rs", "mod.rs"]
  );
  let (source, index) = (file(&files, "entity.rs"), file(&files, "mod.rs"));

  assert!(index.contains("pub mod entity;"));
  assert!(index.contains("#![allow(unsafe_code)]"));
  assert!(source.contains("pub unsafe fn get_entity_coords(entity: crate::Entity, alive: bool) -> crate::Vector3 {"));
  assert!(source.contains("let mut __args = [__p0[0], __p0[1], u64::from(alive)];"));
  assert!(source.contains("unsafe { crate::invoke(0x6C660BB25792A0F9, &mut __args, &mut __ret) };"));
  assert!(index.contains(concat!(
    r#"NativeInfo { namespace: "ENTITY", name: "GET_ENTITY_COORDS", hash: 0x6C660BB25792A0F9, "#,
    r#"confidence: "guide", params: &[("entity", P::Value(V::Entity)), ("alive", P::Value(V::Bool))], "#,
    r#"ret: Some(V::Vector3) }"#
  )));
}

#[test]
fn a_command_known_only_by_its_hash_is_the_function_of_that_hash() {
  let unnamed = native("_0x18C6D4AAB7600333", &[], ("void", 0));
  let named = native("_NAMED_BY_THE_COMMUNITY", &[], ("void", 0));
  let both = catalog(
    "MISC",
    &[("0x18C6D4AAB7600333", unnamed), ("0x0000000000000001", named)],
  );
  let files = generate(&both, None).expect("the catalog is valid").files;
  let source = file(&files, "misc.rs");
  assert!(source.contains("pub unsafe fn _0x18c6d4aab7600333() {"));
  assert!(source.contains("crate::invoke(0x18C6D4AAB7600333, &mut [], &mut [])"));
  assert!(source.contains("pub unsafe fn named_by_the_community() {"));
  assert!(source.contains("crate::invoke(0x0000000000000001, &mut [], &mut [])"));
}

#[test]
fn a_command_known_only_by_its_hash_is_skipped_when_a_value_cannot_be_passed() {
  let odd = native("_0x00000000000000AA", &[("matrix", "Matrix", 4, "")], ("void", 0));
  let fine = native("FINE", &[], ("void", 0));
  let both = catalog("MISC", &[("0x00000000000000AA", odd), ("0x0000000000000001", fine)]);
  let generated = generate(&both, None).expect("the named command is enough");
  let unknown = KindError {
    ty: "Matrix".to_owned(),
    cells: 4,
  };
  assert_eq!(generated.skipped, vec![(0xAA, unknown)]);
  assert!(
    generated
      .files
      .iter()
      .all(|file| !file.source.contains("00000000000000AA"))
  );
  assert!(file(&generated.files, "misc.rs").contains("pub unsafe fn fine() {"));
}

#[test]
fn a_patched_pointer_is_a_mutable_reference_written_back_after_the_call() {
  let dimensions = native(
    "GET_MODEL_DIMENSIONS",
    &[("model", "Hash", 1, "wrapper:i64"), ("minimum", "Vector3*", 1, "")],
    ("void", 0),
  );
  let patches = r#"{ "natives": { "0x2FAB58182347222A": { "parameters": {
    "minimum": { "ref": "Vector3Ref", "direction": "out" } } } } }"#;
  let files = generate(&catalog("MISC", &[("0x2FAB58182347222A", dimensions)]), Some(patches))
    .expect("valid")
    .files;
  let source = file(&files, "misc.rs");
  assert!(source.contains("pub unsafe fn get_model_dimensions(model: u64, minimum: &mut crate::Vector3) {"));
  assert!(source.contains("let mut __p1: [f32; 4] = Default::default();"));
  assert!(source.contains("*minimum = crate::Vector3::from_lanes(__p1);"));
}

#[test]
fn an_unchecked_pointer_is_a_reference_of_the_declared_type_passed_through_a_temporary() {
  let params = [
    ("height", "float*", 1, ""),
    ("normal", "Vector3*", 1, ""),
    ("data", "Any*", 1, ""),
  ];
  let probe = native("PROBE", &params, ("void", 0));
  let files = generate(&catalog("WATER", &[("0x0000000000000006", probe)]), None)
    .expect("the catalog is valid")
    .files;
  let source = file(&files, "water.rs");
  assert!(
    source
      .contains("pub unsafe fn probe(height: &mut f32, normal: &mut crate::Vector3, data: *mut ::core::ffi::c_void) {")
  );
  // Sixteen bytes for the float too: the handler may write a vector there.
  assert!(source.contains("let mut __p0: [f32; 4] = [*height, 0.0, 0.0, 0.0];"));
  assert!(source.contains("let mut __p1: [f32; 4] = normal.to_lanes();"));
  assert!(source.contains("let mut __args = [__p0.as_mut_ptr() as u64, __p1.as_mut_ptr() as u64, data as u64];"));
  assert!(source.contains("*height = __p0[0];"));
  assert!(source.contains("*normal = crate::Vector3::from_lanes(__p1);"));
  assert!(file(&files, "mod.rs").contains(concat!(
    r#"params: &[("height", P::Reference { pointee: T::Float, access: A::Unchecked }), "#,
    r#"("normal", P::Reference { pointee: T::Vector3, access: A::Unchecked }), ("data", P::Pointer)], ret: None"#
  )));
}

#[test]
fn a_type_the_generator_does_not_know_stops_the_generation() {
  let odd = native("ODD", &[("matrix", "Matrix", 4, "")], ("void", 0));
  assert_eq!(
    generate(&catalog("MISC", &[("0x0000000000000002", odd)]), None),
    Err(GenerateError::Kind {
      command: "ODD".to_owned(),
      error: KindError {
        ty: "Matrix".to_owned(),
        cells: 4
      }
    })
  );
  // A known type in the wrong number of cells is unknown too.
  assert_eq!(
    kind::param(&value("Ped", 1, ""), None),
    Err(KindError {
      ty: "Ped".to_owned(),
      cells: 1
    })
  );
  assert_eq!(
    kind::ret(&value("void", 1, "")),
    Err(KindError {
      ty: "void".to_owned(),
      cells: 1
    })
  );
}

#[test]
fn two_commands_under_one_function_name_stop_the_generation() {
  let twins = catalog(
    "PED",
    &[
      ("0x0000000000000003", native("_IS_PED", &[], ("void", 0))),
      ("0x0000000000000004", native("IS_PED", &[], ("void", 0))),
    ],
  );
  assert_eq!(
    generate(&twins, None),
    Err(GenerateError::SameName {
      namespace: "PED".to_owned(),
      function: "is_ped".to_owned()
    })
  );
}

#[test]
fn a_catalog_that_is_not_shaped_as_expected_is_refused() {
  assert!(matches!(
    generate("[", None),
    Err(GenerateError::Catalog(CatalogError::Json(_)))
  ));
  let no_cells =
    r#"{ "MISC": { "0x0000000000000005": { "name": "X", "params": [], "return_type": "void", "vi": {} } } }"#;
  assert!(matches!(
    generate(no_cells, None),
    Err(GenerateError::Catalog(CatalogError::Shape { .. }))
  ));
}

#[test]
fn widths_and_strings_follow_the_catalogs_evidence() {
  assert_eq!(
    kind::param(&value("int", 1, "wrapper:i32"), None),
    Ok(Param::Plain(Plain::Int { wide: false }))
  );
  assert_eq!(
    kind::param(&value("int", 1, "x | wrapper:i64"), None),
    Ok(Param::Plain(Plain::Int { wide: true }))
  );
  assert_eq!(
    kind::ret(&value("Hash", 1, "wrapper:i64")),
    Ok(Ret::Plain(Plain::Hash { wide: true }))
  );
  assert_eq!(kind::ret(&value("Ped", 2, "")), Ok(Ret::Plain(Plain::Handle("Ped"))));
  assert_eq!(kind::ret(&value("void", 0, "")), Ok(Ret::Void));

  let unpacked = value("const char*", 1, "wrapper:string-unpack");
  assert_eq!(kind::param(&unpacked, None), Ok(Param::Text));
  let passed_on = value("const char*", 1, "wrapper:i64");
  assert_eq!(kind::param(&passed_on, None), Ok(Param::Pointer { constant: true }));
  assert_eq!(kind::param(&passed_on, Some(&Patch::Text)), Ok(Param::Text));
  assert_eq!(
    kind::param(&value("Any*", 1, ""), None),
    Ok(Param::Pointer { constant: false })
  );
  assert_eq!(
    kind::param(&value("float*", 1, ""), None),
    Ok(Param::Declared(Pointee::Float))
  );
  assert_eq!(
    kind::param(&value("Vector3*", 1, "wrapper:i64"), None),
    Ok(Param::Declared(Pointee::Vector3))
  );

  let out = Patch::Out {
    pointee: Pointee::Float,
    inout: false,
  };
  assert_eq!(
    kind::param(&value("float*", 1, ""), Some(&out)),
    Ok(Param::Out {
      pointee: Pointee::Float,
      inout: false
    })
  );
  // A patch that does not fit its parameter is a mistake, not something to pass over.
  assert!(kind::param(&value("float", 1, ""), Some(&out)).is_err());
}

#[test]
fn a_patched_value_takes_the_type_and_the_name_the_patch_gives_it() {
  // Two cells are a vector or an entity, and the catalog guessed the vector.
  let quaternion = native(
    "GET_ENTITY_QUATERNION",
    &[("vec0", "Vector3", 2, "cmd-proto:__m128 **"), ("w", "float*", 1, "")],
    ("void", 0),
  );
  let patches = r#"{ "natives": { "0x2EDAE1E0ED4ED0A7": { "parameters": {
    "vec0": { "type": "Entity", "name": "entity" } } } } }"#;
  let files = generate(&catalog("ENTITY", &[("0x2EDAE1E0ED4ED0A7", quaternion)]), Some(patches))
    .expect("valid")
    .files;
  assert!(
    file(&files, "entity.rs").contains("pub unsafe fn get_entity_quaternion(entity: crate::Entity, w: &mut f32) {")
  );
  assert!(file(&files, "mod.rs").contains(r#"params: &[("entity", P::Value(V::Entity)), "#));

  let retyped = |ty: &str| Patch::Value {
    ty: ty.to_owned(),
    name: None,
  };
  let two_cells = value("Vector3", 2, "");
  assert_eq!(
    kind::param(&two_cells, Some(&retyped("Ped"))),
    Ok(Param::Plain(Plain::Handle("Ped")))
  );
  // A type of another size than the cells the handler takes, and a pointer made a value, are mistakes.
  assert!(kind::param(&two_cells, Some(&retyped("int"))).is_err());
  assert!(kind::param(&value("float*", 1, ""), Some(&retyped("float"))).is_err());
}

#[test]
fn names_are_rust_identifiers() {
  assert_eq!(
    names::function("_GET_PED_IN_TRANSPORT_SEAT"),
    "get_ped_in_transport_seat"
  );
  assert_eq!(names::function("VI_CREATE_PED_ASYNC_V2"), "vi_create_ped_async_v2");
  assert_eq!(
    names::function("GET_GROUND_Z_FOR_3D_COORD"),
    "get_ground_z_for_3d_coord"
  );
  assert_eq!(names::module("_UNNAMED"), "unnamed");
  assert_eq!(names::module("PED"), "ped");
  assert_eq!(
    names::parameters(["modelHash", "type", "", "p0", "type", "outX"]),
    ["model_hash", "type_", "p2", "p0", "type__4", "out_x"]
  );
}
