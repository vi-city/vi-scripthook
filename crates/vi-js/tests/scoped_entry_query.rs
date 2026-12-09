//! The stand-in reads the query position and exclusion payload and copies a keyed record.

#![allow(unsafe_code)]

use std::time::{Duration, Instant};

use vi_js::{Engine, declare};
use vi_natives::{
  KeyedRecordData, NATIVES, PackedHash32Array, ScopedMarkerVariant, ScopedQueryFilter, ScopedQueryFilterDetail,
  ScopedQueryScalar, ScopedQueryTransform, ScopedRecordOptions, ScopedRecordQueryParameters, ScopedRecordQueryResult,
  ScopedRecordTarget, Vector3, commands,
  types::{Entity, HandlePair},
};

const TAGGED_QUERY: u64 = 0xF5DC_24FD_0C88_4394;
const TAGGED_HANDLE: [u64; 2] = [0x0123_4567_89AB_CDEF, 0x0011_2233_4455_6677];
const QUERY: u64 = 0xAC4B_7EBC_A298_778F;
const EXCLUSIONS: [u32; 3] = [713, u32::MAX, 0xEDFE_0123];

/// # Safety
/// The caller supplies an aligned vector, a DWORD result slot, a keyed-record result slot, and an inline array.
unsafe fn inspect(hash: u64, args: &mut [u64], ret: &mut [u64]) {
  if hash == TAGGED_QUERY {
    inspect_tagged_query(args, ret);
    return;
  }
  assert_eq!(hash, QUERY);
  assert_eq!(args.len(), 4);
  assert_eq!(ret.len(), 1);
  assert_eq!(args[0] % 16, 0);
  // SAFETY: both entry points supply a live aligned vector and the packed array's five initialized header cells.
  let (position, array) = unsafe { (*(args[0] as *const [u64; 2]), &*(args[3] as *const [u64; 5])) };
  assert_eq!(position, Vector3::new(1.0, -2.0, 3.0).to_cells());
  assert_eq!(array[2], 4);
  if array[1] == 0 {
    ret[0] = 0;
    return;
  }
  assert_eq!(array[1], EXCLUSIONS.len() as u64);
  // SAFETY: the packed array includes the declared number of initialized DWORDs at +0x28.
  let excluded = unsafe { *((args[3] + 0x28) as *const [u32; 3]) };
  assert_eq!(excluded, EXCLUSIONS);
  let [xy, zw] = Vector3::new(4.0, 5.0, -6.0).to_cells();
  let record = [0xAABB_CCDD, 0, xy, zw, 0xDEAD_0000_0000_0000, 0, 0];
  // SAFETY: both output slots are writable. The record's last DWORD is at +0x30.
  unsafe {
    (args[1] as *mut u32).write(29);
    (args[2] as *mut u8).copy_from_nonoverlapping(record.as_ptr().cast::<u8>(), 52);
  }
  ret[0] = 1;
}

fn inspect_tagged_query(args: &[u64], ret: &mut [u64]) {
  assert_eq!(args.len(), 4);
  assert_eq!(args[2] % 16, 0);
  assert_eq!(ret.len(), 1);
  // SAFETY: both callers provide a live 224-byte query record and a writable 12-byte result.
  let (words, result) = unsafe { (&*(args[2] as *const [u32; 56]), &mut *(args[3] as *mut [u32; 3])) };
  if args[..2] == [0, 0] {
    *result = [1, 0, 0];
    return;
  }
  assert_eq!(&args[..2], &TAGGED_HANDLE);
  assert_eq!(&words[..9], &[1, 1, 1, 0, 1, 0x9456, 2, 3, 19]);
  assert_eq!(&words[10..16], &[0x4512, 1, 1.25f32.to_bits(), 0, 0, 1]);
  assert_eq!(
    &words[16..22],
    &[2.0f32.to_bits(), 5.0f32.to_bits(), 9.0f32.to_bits(), 0x0101, 6, 4]
  );
  assert_eq!(&words[22..32], &[0.5f32.to_bits(), 1, 0, 0, 1, 7, 0, 0, 1, 0]);
  assert_eq!(
    &words[32..37],
    &[0x89AB_CDEF, 0x0123_4567, 0x4455_6677, 0x0011_2233, 22798]
  );
  assert_eq!(&words[40..44], &[1, 0, 0, 0]);
  assert_eq!(
    &words[44..52],
    &[1.0f32, -2.0, 3.0, 0.0, 4.0, 5.0, -6.0, 0.0].map(f32::to_bits)
  );
  assert_eq!(words[52], 0x0002_0101);
  *result = [1, 0xEFEF_ABCD, 3];
  ret[0] = 1;
}

fn check_tagged_query(engine: &Engine) {
  let params = ScopedRecordQueryParameters {
    scalar: Some(ScopedQueryScalar::Boolean(true)),
    target: Some(ScopedRecordTarget::Marker {
      key: 0x9456,
      variant: ScopedMarkerVariant::Second,
      origin: 19,
    }),
    filter: ScopedQueryFilter {
      flags: 0x4512,
      float_30: Some(1.25),
      float_38: None,
      detail: Some(ScopedQueryFilterDetail {
        vector: Vector3::new(2.0, 5.0, 9.0),
        option_4d: Some(true),
        option_4f: None,
        byte_50: 6,
        byte_54: 4,
      }),
      options: ScopedRecordOptions::Set(ScopedRecordTarget::Fraction { value: 0.5, origin: 7 }),
    },
    transform: Some(ScopedQueryTransform::Entity {
      entity: Entity(TAGGED_HANDLE),
      bone_key: Some(22798),
      position: Vector3::new(1.0, -2.0, 3.0),
      vector_c0: Vector3::new(4.0, 5.0, -6.0),
      mode: 2,
    }),
  };
  let mut result = ScopedRecordQueryResult::default();
  // SAFETY: the mock only inspects and writes the live records this wrapper passes.
  assert!(unsafe { commands::try_query_scoped_record_tagged_value(HandlePair(TAGGED_HANDLE), &params, &mut result) });
  assert!(result.initialized());
  assert_eq!(result.value(), 0xEFEF_ABCD);
  assert_eq!(result.tag(), 3);

  let native = NATIVES
    .iter()
    .find(|native| native.hash == TAGGED_QUERY)
    .expect("tagged query was generated");
  assert_eq!(
    declare::signature(native).as_deref(),
    Some("(record: HandlePair | null, parameters: ScopedRecordQueryParameters): [boolean, ScopedRecordQueryResult]")
  );
  assert!(declare::types([native]).contains("type ScopedRecordOptions"));
  let script = "
    const query = natives.tryQueryScopedRecordTaggedValue;
    const record = '0123456789ABCDEF0011223344556677';
    const params = {
      scalar:{kind:'boolean',value:true}, target:{kind:'marker',key:0x9456,variant:2,origin:19},
      filter:{ flags:0x4512, float30:1.25, float38:null,
        detail:{vector:{x:2,y:5,z:9},option4d:true,option4f:null,byte50:6,byte54:4},
        options:{kind:'set',target:{kind:'fraction',value:0.5,origin:7}} },
      transform:{ kind:'entity',entity:record,boneKey:22798,mode:2,
        position:{x:1,y:-2,z:3},vectorC0:{x:4,y:5,z:-6} }
    };
    const [found,result] = query(record, params);
    const [missing,empty] = query(null,{...params,scalar:null,target:null,transform:null});
    let rejected = false;
    try { query(record, {...params,transform:{...params.transform,boneKey:0}}); }
    catch (error) { rejected = error instanceof TypeError; }
    return found && result.initialized && result.value === 0xEFEFABCD && result.tag === 3 &&
      !missing && empty.initialized && empty.tag === 0 && empty.value === 0 && rejected;";
  let id = engine.eval(script, None, Instant::now()).expect("the script runs");
  assert_eq!(engine.eval_result(id), Some(Ok("true".to_owned())));
}

#[test]
fn scoped_entry_query_reads_inline_hashes_and_returns_the_selected_record() {
  vi_natives::set_invoker(inspect).expect("the mock is installed");
  let exclusions = PackedHash32Array::new(&EXCLUSIONS).expect("the input can be packed");
  let mut entry = KeyedRecordData::default();
  let mut id = 0;
  // SAFETY: this process invokes only its mock, with live input and output storage.
  assert!(unsafe {
    commands::try_find_scoped_entry_excluding_keys(&Vector3::new(1.0, -2.0, 3.0), &mut id, &mut entry, &exclusions)
  });
  assert_eq!(id, 29);
  assert_eq!(entry.key(), 0xAABB_CCDD);

  let native = NATIVES.iter().find(|native| native.hash == QUERY).unwrap();
  assert_eq!(
    declare::signature(native).as_deref(),
    Some(
      "(position: Vector3Like | null, excludedIds: readonly (number | bigint)[]): [boolean, number, KeyedRecordData]"
    )
  );
  let engine = Engine::new(Duration::from_millis(300)).expect("the engine starts");
  let job = engine
    .eval(
      "const position = {x:1,y:-2,z:3};
     let rejected = false;
     try { natives.tryFindScopedEntryExcludingKeys(position, [713,'bad']); }
     catch (error) { rejected = error instanceof TypeError; }
     const [ok,id,entry] = natives.tryFindScopedEntryExcludingKeys(position, [713,-1n,0xEDFE0123]);
     const [found,emptyId,emptyEntry] = natives.tryFindScopedEntryExcludingKeys(position, []);
     return rejected && ok && id === 29 && entry.key === 0xAABBCCDD && entry.position.z === -6 &&
       entry.typeHash === 0xDEAD0000 && !found && emptyId === 0 && emptyEntry.key === 0;",
      None,
      Instant::now(),
    )
    .expect("the code runs");
  assert_eq!(engine.eval_result(job), Some(Ok("true".to_owned())));
  check_tagged_query(&engine);
}
