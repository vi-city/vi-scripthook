use crate::{PreparedInputRecord, ScopedRecordOptions, ScopedRecordTarget, Vector3, records::pair, types::Entity};

pub enum ScopedQueryScalar {
  Boolean(bool),
  Number(u32),
}

pub struct ScopedQueryFilterDetail {
  pub vector: Vector3,
  pub option_4d: Option<bool>,
  pub option_4f: Option<bool>,
  pub byte_50: u8,
  pub byte_54: u8,
}

pub struct ScopedQueryFilter {
  pub flags: u32,
  pub float_30: Option<f32>,
  pub float_38: Option<f32>,
  pub detail: Option<ScopedQueryFilterDetail>,
  pub options: ScopedRecordOptions,
}

pub enum ScopedQueryTransform {
  Position {
    position: Vector3,
    vector_c0: Vector3,
  },
  Entity {
    entity: Entity,
    bone_key: Option<u32>,
    position: Vector3,
    vector_c0: Vector3,
    mode: u8,
  },
}

pub struct ScopedRecordQueryParameters {
  pub scalar: Option<ScopedQueryScalar>,
  pub target: Option<ScopedRecordTarget>,
  pub filter: ScopedQueryFilter,
  pub transform: Option<ScopedQueryTransform>,
}

impl ScopedRecordQueryParameters {
  pub fn prepare(&self) -> PreparedInputRecord<'static> {
    // Build 1.0.2.1, 0x144480F40 decodes the two selectors and the embedded filter and transform.
    let mut words = [0; 56];
    if let Some(scalar) = &self.scalar {
      let (value, tag) = match *scalar {
        ScopedQueryScalar::Boolean(value) => (u32::from(value), 1),
        ScopedQueryScalar::Number(value) => (value, 2),
      };
      words[..3].copy_from_slice(&[1, value, tag]);
    }
    if let Some(target) = &self.target {
      put_cells(&mut words[3..9], target.cells());
    }
    self.filter.put_words(&mut words);
    if let Some(transform) = &self.transform {
      transform.put_words(&mut words);
    }
    PreparedInputRecord::plain(std::array::from_fn::<_, 28, _>(|index| {
      pair(words[index * 2], words[index * 2 + 1])
    }))
  }
}

fn put_cells<const N: usize>(words: &mut [u32], cells: [u64; N]) {
  for (words, cell) in words.chunks_exact_mut(2).zip(cells) {
    words[0] = cell as u32;
    words[1] = (cell >> 32) as u32;
  }
}

impl ScopedQueryFilter {
  fn put_words(&self, words: &mut [u32; 56]) {
    words[10] = self.flags;
    if let Some(value) = self.float_30 {
      words[11] = 1;
      words[12] = value.to_bits();
    }
    if let Some(value) = self.float_38 {
      words[13] = 1;
      words[14] = value.to_bits();
    }
    if let Some(detail) = &self.detail {
      words[15] = 1;
      let [xy, zw] = detail.vector.to_cells();
      put_cells(&mut words[16..20], [xy, zw]);
      words[19] = u32::from_le_bytes([
        u8::from(detail.option_4d.is_some()),
        u8::from(detail.option_4d.unwrap_or(false)),
        u8::from(detail.option_4f.is_some()),
        u8::from(detail.option_4f.unwrap_or(false)),
      ]);
      words[20] = u32::from(detail.byte_50);
      words[21] = u32::from(detail.byte_54);
    }
    put_cells(&mut words[22..32], self.options.cells());
  }
}

impl ScopedQueryTransform {
  fn put_words(&self, words: &mut [u32; 56]) {
    let (position, vector_c0) = match *self {
      Self::Position { position, vector_c0 } => (position, vector_c0),
      Self::Entity {
        entity,
        bone_key,
        position,
        vector_c0,
        mode,
      } => {
        put_cells(&mut words[32..36], entity.0);
        words[36] = bone_key.unwrap_or(0);
        words[52] = u32::from_le_bytes([1, u8::from(bone_key.is_some()), mode, 0]);
        (position, vector_c0)
      }
    };
    words[40] = 1;
    put_cells(&mut words[44..48], position.to_cells());
    put_cells(&mut words[48..52], vector_c0.to_cells());
  }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(transparent)]
pub struct ScopedRecordQueryResult([u64; 2]);

impl ScopedRecordQueryResult {
  pub fn from_cells(cells: [u64; 2]) -> Self {
    Self(cells)
  }

  pub fn to_cells(self) -> [u64; 2] {
    self.0
  }

  pub fn initialized(&self) -> bool {
    self.0[0] as u8 != 0
  }

  pub fn value(&self) -> u32 {
    (self.0[0] >> 32) as u32
  }

  pub fn tag(&self) -> u8 {
    self.0[1] as u8
  }
}
