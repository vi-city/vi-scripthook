use vi_core::script_field::{BUCKET_BYTES, Registry, RegistryError, SharedProvider, provider_hash};

const BASE: usize = 0x1000;
const KEY: u32 = 0xC364_B9D1;

fn header(buckets: u32, used: u32, storage: u64) -> [u8; 16] {
  let mut header = [0; 16];
  header[0..4].copy_from_slice(&buckets.to_le_bytes());
  header[4..8].copy_from_slice(&used.to_le_bytes());
  header[8..].copy_from_slice(&storage.to_le_bytes());
  header
}

#[test]
fn provider_lookup_probes_a_wrapped_bucket_and_compares_the_full_key() {
  let registry = Registry::from_header(header(2, 18, BASE as u64)).expect("two 16-slot buckets");
  let expected = SharedProvider {
    value: 0x3200,
    control: 0x8200,
  };
  let mut groups = [[0u8; BUCKET_BYTES]; 2];
  let hash = provider_hash(KEY);
  let start = (hash >> 7 & 1) as usize;
  let tag = (hash & 0x7F) as u8;
  groups[start][..16].fill(0xFE); // A tombstone does not end a probe.
  groups[start][0] = tag;
  groups[start][16..20].copy_from_slice(&(KEY ^ 1).to_le_bytes());
  groups[start ^ 1][..16].fill(0x80);
  groups[start ^ 1][3] = tag;
  let field = 16 + 3 * 24;
  groups[start ^ 1][field..field + 4].copy_from_slice(&KEY.to_le_bytes());
  groups[start ^ 1][field + 8..field + 16].copy_from_slice(&(expected.value as u64).to_le_bytes());
  groups[start ^ 1][field + 16..field + 24].copy_from_slice(&(expected.control as u64).to_le_bytes());

  let read = |at, out: &mut [u8; BUCKET_BYTES]| {
    *out = groups[(at - BASE) / BUCKET_BYTES];
    true
  };
  assert_eq!(registry.find(KEY, hash, read), Ok(Some(expected)));
  assert_eq!(registry.find(KEY ^ 2, hash, read), Ok(None));
  assert_eq!(registry.find(KEY, hash, |_, _| false), Err(RegistryError::Unreadable));
}

#[test]
fn invalid_registry_headers_cannot_supply_a_provider() {
  assert!(matches!(
    Registry::from_header(header(3, 1, 0x1000)),
    Err(RegistryError::Layout)
  ));
  assert!(matches!(
    Registry::from_header(header(2, 33, 0x1000)),
    Err(RegistryError::Layout)
  ));
  assert!(matches!(
    Registry::from_header(header(2, 1, 0x1001)),
    Err(RegistryError::Layout)
  ));
  let empty = Registry::from_header(header(0, 0, 0)).expect("empty registry");
  assert_eq!(
    empty.find(KEY, KEY, |_, _| panic!("empty registry has no storage")),
    Ok(None)
  );
}
