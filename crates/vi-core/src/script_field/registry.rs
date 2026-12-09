//! Read-only lookup in the game's 16-slot bucket tables.

const SLOTS: usize = 16;
const ENTRY_BYTES: usize = 24;
const EMPTY: u8 = 0x80;
pub const BUCKET_BYTES: usize = SLOTS + SLOTS * ENTRY_BYTES;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SharedProvider {
  pub value: usize,
  pub control: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegistryError {
  Layout,
  Unreadable,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Registry {
  buckets: usize,
  storage: usize,
}

impl Registry {
  pub fn from_header(bytes: [u8; 16]) -> Result<Self, RegistryError> {
    let buckets = read::<4>(&bytes, 0)
      .map(u32::from_le_bytes)
      .ok_or(RegistryError::Layout)? as usize;
    let used = read::<4>(&bytes, 4)
      .map(u32::from_le_bytes)
      .ok_or(RegistryError::Layout)? as usize;
    let raw = read::<8>(&bytes, 8)
      .map(u64::from_le_bytes)
      .ok_or(RegistryError::Layout)?;
    let storage = usize::try_from(raw).map_err(|_| RegistryError::Layout)?;
    if buckets == 0 && used == 0 && storage == 0 {
      return Ok(Self { buckets, storage });
    }
    if !buckets.is_power_of_two() || storage == 0 || !storage.is_multiple_of(16) {
      return Err(RegistryError::Layout);
    }
    if used > buckets.checked_mul(SLOTS).ok_or(RegistryError::Layout)?
      || buckets
        .checked_mul(BUCKET_BYTES)
        .and_then(|size| storage.checked_add(size))
        .is_none()
    {
      return Err(RegistryError::Layout);
    }
    Ok(Self { buckets, storage })
  }

  pub fn find(
    self,
    key: u32,
    hash: u32,
    mut read_bucket: impl FnMut(usize, &mut [u8; BUCKET_BYTES]) -> bool,
  ) -> Result<Option<SharedProvider>, RegistryError> {
    if self.buckets == 0 {
      return Ok(None);
    }
    let mask = self.buckets - 1;
    let start = (hash >> 7) as usize & mask;
    let tag = (hash & 0x7F) as u8;
    let mut bytes = [0; BUCKET_BYTES];
    for dist in 0..self.buckets {
      let index = start.wrapping_add(dist) & mask;
      if !read_bucket(self.storage + index * BUCKET_BYTES, &mut bytes) {
        return Err(RegistryError::Unreadable);
      }
      let controls = &bytes[..SLOTS];
      for (slot, &control) in controls.iter().enumerate() {
        let at = SLOTS + slot * ENTRY_BYTES;
        if control == tag && read(&bytes, at).map(u32::from_le_bytes) == Some(key) {
          let pointer = |off| {
            let word = read(&bytes, at + off).map(u64::from_le_bytes)?;
            usize::try_from(word).ok().filter(|&address| address != 0)
          };
          return match (pointer(8), pointer(16)) {
            (Some(value), Some(control)) => Ok(Some(SharedProvider { value, control })),
            _ => Ok(None),
          };
        }
      }
      if controls.contains(&EMPTY) {
        return Ok(None);
      }
    }
    Ok(None)
  }
}

/// 0x1459D4590 scrambles provider keys before probing. The field sink uses
/// the original key directly (0x14185A690).
pub fn provider_hash(key: u32) -> u32 {
  let key = (key ^ (key >> 16)).wrapping_mul(0x85EB_CA6B);
  let key = (key ^ (key >> 13)).wrapping_mul(0xC2B2_AE35);
  key ^ (key >> 16)
}

fn read<const N: usize>(bytes: &[u8], at: usize) -> Option<[u8; N]> {
  bytes.get(at..at + N)?.try_into().ok()
}
