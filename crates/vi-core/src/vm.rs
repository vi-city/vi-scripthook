//! Game functions located by their code rather than by a command's hash.

use std::fmt;

use crate::{
  builds,
  pattern::Pattern,
  pe::{ImageView, SECTION_EXECUTE},
};

/// Resolves a two-cell Entity handle to the engine object after checking its runtime type. Build 1.0.2.1,
/// IDA 0x140350170. Check the code at the known RVA before making this internal entry point available.
pub fn entity_resolver(image: &ImageView<'_>) -> Result<u32, VmError> {
  const RVA: u32 = 0x0035_0170;
  const BODY: &str = "56 48 83 EC 20 E8 56 71 0E 00 48 85 C0 74 1E 48 89 C6 48 8B 00 BA 14 96 38 B1 \
                      48 89 F1 FF 50 08 84 C0 74 09 48 89 F0 48 83 C4 20 5E C3";
  if builds::identify(image.headers()).is_none_or(|build| build.version != "1.0.2.1") {
    return Err(VmError::NotFound);
  }
  let pattern = Pattern::parse(BODY).expect("the entity resolver pattern is well formed");
  let code = image.slice(RVA, pattern.len()).ok_or(VmError::NotFound)?;
  pattern.matches(code).then_some(RVA).ok_or(VmError::NotFound)
}

/// The start of the function a script's calls of the methods of the VM's own types go through: it finds the
/// method's handler by the method's index and calls it with a `CallContext`. A script's calls of the game's
/// commands do not: the interpreter calls a command's handler itself (0x3DE7411). Checked in IDA on build
/// 1.0.2.1, where it is at RVA `0x3DE2250`, called from the interpreter loop (`0x3DE2550`) and from the VM's
/// `invoke` (`0x3DE1F10`). Signature: `u32 (vm*, u32 method, u64* args, u64* ret, i32 argc)`, `argc` -1 for the
/// method's own count. The `??` are the `jb` past the table lookup and the table's RIP-relative address.
pub const DISPATCH: &str = "41 56 56 57 55 53 48 83 EC 40 8B AC 24 90 00 00 00 4C 89 CB 4D 89 C6 89 D7 48 89 CE \
                            0F BA E2 1E 72 ?? B8 10 0E 00 00 4C 8D 05 ?? ?? ?? ?? C4 E2 78 F7 CF 0F B7 C7 89 CA \
                            C1 E0 05 C1 E2 07 48 8D 0C CA 49 03 44 08 28";

/// The hash `GET_FRAME_COUNT` answers to, whose handler leads to the frame counter.
pub const GET_FRAME_COUNT: u64 = 0x030E_FF3E_8820_56A7;

/// How far into the handler of `GET_FRAME_COUNT` its call of the counter's reader may be. On build 1.0.2.1 it is
/// at +0x0E, after the `argc` test: `call reader`, and the reader is `mov eax, [rip+counter]; ret`.
const READER_CALL_WITHIN: usize = 0x20;
const CALL_REL32: u8 = 0xE8;
/// `mov eax, [rip+disp32]`, then `ret`.
const READ_COUNTER: [u8; 2] = [0x8B, 0x05];
const RET: u8 = 0xC3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VmError {
  NotFound,
  /// The pattern is at more than one place, by RVA.
  Ambiguous(Vec<u32>),
}

impl fmt::Display for VmError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      VmError::NotFound => f.write_str("not found"),
      VmError::Ambiguous(rvas) => {
        let rvas: Vec<String> = rvas.iter().map(|rva| format!("{rva:#X}")).collect();
        write!(f, "found at {} places: {}", rvas.len(), rvas.join(", "))
      }
    }
  }
}

impl std::error::Error for VmError {}

/// The RVA of the one place in the image's code where `pattern` is.
pub fn find_unique(image: &ImageView<'_>, pattern: &Pattern) -> Result<u32, VmError> {
  let mut found = Vec::new();
  for section in &image.headers().sections {
    if section.characteristics & SECTION_EXECUTE == 0 {
      continue;
    }
    let Some(code) = image.slice_from(section.rva) else {
      continue;
    };
    let code = &code[..code.len().min(section.virtual_size as usize)];
    found.extend(
      pattern
        .find_all(code)
        .filter_map(|at| section.rva.checked_add(u32::try_from(at).ok()?)),
    );
  }
  match found.as_slice() {
    [] => Err(VmError::NotFound),
    [rva] => Ok(*rva),
    _ => Err(VmError::Ambiguous(found)),
  }
}

/// The RVA of the function every method call goes through.
pub fn dispatch(image: &ImageView<'_>) -> Result<u32, VmError> {
  let pattern = Pattern::parse(DISPATCH).expect("the dispatch pattern is well formed");
  find_unique(image, &pattern)
}

/// Checks the TLS accesses used by the dispatcher, GC, and active script lookup in build 1.0.2.1.
pub fn supports_native_stack_roots(image: &ImageView<'_>) -> bool {
  builds::identify(image.headers()).is_some_and(|build| build.version == "1.0.2.1")
    && [
      (
        0x03DE_22E3,
        "65 48 8B 04 25 58 00 00 00 48 8B 18 48 8B 83 70 14 00 00 8B 80 88 39 00 00 FF 84 83 70 12 00 00",
      ),
      (0x0067_1607, "41 8B 86 88 39 00 00 48 8B 09 83 BC 81 60 14 00 00 00"),
      (0x03E1_B0E3, "8B 89 88 39 00 00 48 8B 00 83 BC 88 70 12 00 00 00"),
      (
        0x04F6_1F09,
        "48 8B 00 48 8B 90 78 14 00 00 31 C0 48 85 D2 75 03 89 01 C3 48 8B 42 08 8B 80 48 03 00 00",
      ),
    ]
    .into_iter()
    .all(|(rva, bytes)| {
      let pattern = Pattern::parse(bytes).expect("the native stack root pattern is well formed");
      image
        .slice(rva, pattern.len())
        .is_some_and(|code| pattern.matches(code))
    })
}

/// The VM's read-only program type search, build 1.0.2.1, IDA 0x140C275F0.
pub fn script_type_lookup(image: &ImageView<'_>) -> Option<u32> {
  const RVA: u32 = 0x00C2_75F0;
  const BODY: &str = "56 57 53 48 83 EC 20 48 89 CF 8B 89 C8 00 00 00 48 89 D6 E8 68 EB 3D FF 84 C0";
  if builds::identify(image.headers())?.version != "1.0.2.1" {
    return None;
  }
  let pattern = Pattern::parse(BODY).expect("the type lookup pattern is well formed");
  pattern.matches(image.slice(RVA, pattern.len())?).then_some(RVA)
}

/// The VM object allocator used for managed animation input, build 1.0.2.1, IDA 0x1407CD470.
pub fn animation_data_allocator(image: &ImageView<'_>) -> Option<u32> {
  let build = builds::identify(image.headers())?;
  verified_rva(
    image,
    build.managed.new_object,
    "56 57 53 48 83 EC 30 48 8D 5C 24 28 48 89 CE 48 89 D7 48 89 D1 4C 8D 44 24 20 48 89 DA \
     E8 2E FE D2 04 48 8B 13 48 89 F9 E8 A3 BD B9 04 F6 47 6D 40 48 89 C3 74 0A \
     48 8D 4B 08 FF 97 90 00 00 00 48 8B 05 C1 0C 40 0A 48 89 1E",
  )
}

pub struct ManagedArrayRvas {
  pub allocate: u32,
  pub store_ref: u32,
}

/// Build 1.0.2.1. The interpreter's array opcode (0x143DE86BD) calls 0x140AEB590, which forwards the
/// element descriptor and capacity to this allocator. Its value-type branch returns a null pointer
/// when allocation fails. Field stores in the interpreter (0x143DE5342) use the same card-marking rule
/// as the separate write barrier at 0x143E20F10.
pub fn managed_array_routines(image: &ImageView<'_>) -> Option<ManagedArrayRvas> {
  let allocate = verified_rva(
    image,
    0x051A_42F0,
    "41 56 56 57 53 48 83 EC 48 8B 41 6C 89 D6 48 89 CF A8 1C 0F 84 9E 00 00 00 \
     8B 4F 08 44 0F B7 77 70 65 4C 8B 14 25 58 00 00 00 89 F2 49 0F AF D6 83 E1 07 \
     83 F9 06 49 8B 0A 44 8A 57 72 C6 44 24 30 00 48 C7 44 24 20 28 00 00 00",
  )?;
  // Check the value-array header initializer: length and capacity at +8/+12, element stride at
  // +16, and the element descriptor at +32. The allocation above reserves 40 bytes before the data.
  verified_rva(
    image,
    0x051A_4384,
    "48 89 D9 48 89 FA 41 89 F0 41 89 F1 44 89 74 24 20 E8 66 00 00 00",
  )?;
  verified_rva(
    image,
    0x051A_4422,
    "E8 99 76 C4 FF 89 6E 08 89 5E 0C 44 89 76 10 48 89 7E 20",
  )?;
  let store_ref = verified_rva(
    image,
    0x03E2_0F10,
    "48 89 11 48 8B 05 5E D2 DA 06 4C 8D 80 FF FF 1F 00 48 39 D0 0F 96 C0 49 39 D0 \
     0F 93 C2 20 C2 80 FA 01 75 27 48 2B 0D AD D2 DA 06 0F 92 C0 48 81 F9 00 00 00 01 \
     0F 93 C2 08 C2 75 0F 48 8B 05 A5 D2 DA 06 48 C1 E9 09 C6 04 08 01 C3",
  )?;
  Some(ManagedArrayRvas { allocate, store_ref })
}

pub struct GpsRequestRvas {
  pub apply: u32,
  pub reset: u32,
  pub merge_flags: u32,
  pub manager: u32,
}

/// Checks the request and its two constructor binders. Each takes the same reentrant script lock
/// and passes the address of the caller's object reference slot to its worker.
pub fn gps_request_routines(image: &ImageView<'_>) -> Option<GpsRequestRvas> {
  // The worker calls 0x140936F40 for the manager, then 0x142A780B0. Its callee takes manager+0x10.
  verified_rva(image, 0x0093_6F40, "48 8B 15 41 0F 29 07 48 89 C8 48 89 10 C3")?;
  verified_rva(image, 0x02A7_80B0, "56 48 83 EC 20 48 89 D6 E8 23 00 00 00 48 8B 4E 48")?;
  verified_rva(
    image,
    0x02A7_8114,
    "4C 8D 7F 10 4C 89 F9 E8 20 CA 58 FD 48 0F BE 03 8A 53 02",
  )?;
  Some(GpsRequestRvas {
    apply: verified_rva(
      image,
      0x03C1_7180,
      "56 57 48 83 EC 28 83 79 10 00 48 89 CE 78 28 48 8D 3D 4A D3 EB 06 48 89 F9 \
       E8 A2 D9 3E FC 48 8B 06 48 8B 08 E8 B7 B6 00 00",
    )?,
    reset: verified_rva(
      image,
      0x03C0_D550,
      "56 57 48 83 EC 28 83 79 10 00 48 89 CE 78 28 48 8D 3D 7A 6F EC 06 48 89 F9 \
       E8 D2 75 3F FC 48 8B 06 48 8B 08 E8 17 FD 01 00",
    )?,
    merge_flags: verified_rva(
      image,
      0x03C0_D5A0,
      "56 57 48 83 EC 28 83 79 10 00 48 89 CE 78 28 48 8D 3D 2A 6F EC 06 48 89 F9 \
       E8 82 75 3F FC 48 8B 06 48 8B 08 E8 D7 F7 01 00",
    )?,
    manager: 0x07BC_7E88,
  })
}

pub struct GpsRecordingRvas {
  pub provider: u32,
  pub vtable: u32,
  pub find_recording: u32,
  pub find_slot: u32,
  pub slots: u32,
}

/// Build 1.0.2.1. GPS mode 1 finds a waypoint recording through provider slot +0x58.
/// The streaming update and unload routines use the lock at recording slot +0x28.
pub fn gps_recording_routines(image: &ImageView<'_>) -> Option<GpsRecordingRvas> {
  for (rva, code) in [
    (
      0x02A7_8424,
      "48 8B 0D 65 A3 1B 05 41 8B 52 18 48 8B 01 FF 50 58 48 85 C0 0F 84 E7 03 00 00 0F B7 50 08",
    ),
    (
      0x02A7_86E0,
      "4C 8B 08 49 FF C0 C4 C1 78 28 04 11 4D 8B 8E F8 F9 02 00 48 83 C2 50",
    ),
    (
      0x059F_5680,
      "48 83 EC 38 C5 F8 29 74 24 20 48 8D 05 1F F2 7A 00 48 8D 0D C0 BC AE 01",
    ),
    (0x022A_D120, "89 D1 E9 99 7A 9F FF"),
    (0x01CA_4BC0, "E9 9B FB FF FF"),
    (
      0x01CA_4760,
      "48 83 EC 28 E8 17 A8 CA 00 66 83 F8 FF 74 16 48 0F BF C0 48 8D 0D 46 0C F1 05 48 8D 04 C0 48 8B 44 C1 08",
    ),
    (
      0x01CA_47AD,
      "48 8D 0C C0 48 83 7C CA 08 00 41 0F 94 C0 0F 95 C0 41 08 D8 75 0F 48 8D 04 CA 83 78 14 00 0F 95",
    ),
    (
      0x01A3_6BF0,
      "56 48 83 EC 20 31 C0 48 89 CE 89 01 C7 41 18 FF FF FF 0F B9 7F 00 00 00 48 89 4E 30 48 B9 00 00 00 00 FF FF FF FF 48 89 4E 28",
    ),
    (
      0x0294_EE90,
      "48 8D 79 28 48 89 CE 48 89 F9 E8 A1 5C 6B FD 48 8B 46 08 48 85 C0 74 1C",
    ),
    (
      0x0294_F164,
      "48 89 D9 E8 D4 59 6B FD 48 8D 4E 18 48 89 FA E8 C8 77 5C 02 8B 44 24 2C",
    ),
  ] {
    verified_rva(image, rva, code)?;
  }
  let find_slot = verified_rva(
    image,
    0x0294_EF80,
    "48 8D 15 39 64 26 05 31 C0 39 0A 74 13 48 FF C0 48 83 C2 48 48 3D 96 00 00 00 75 ED 66 B8 FF FF C3",
  )?;
  Some(GpsRecordingRvas {
    provider: 0x07C3_2790,
    vtable: 0x061A_48B0,
    find_recording: 0x022A_D120,
    find_slot,
    slots: 0x07BB_53C0,
  })
}

pub struct GpsAssistedRouteRvas {
  pub provider: u32,
  pub vtable: u32,
  pub count: u32,
  pub point: u32,
  pub cache: u32,
  pub cache_lock: u32,
}

/// Build 1.0.2.1. Checks the cache reader, publication of a complete entry, and the destination copy.
/// The cache-backed and inline GPS modes both copy all four vector lanes and use the same tail to apply
/// the route key and option. An owned snapshot can therefore use the inline mode.
pub fn gps_assisted_route_routines(image: &ImageView<'_>) -> Option<GpsAssistedRouteRvas> {
  for (rva, code) in [
    (
      0x02A7_84D0,
      "4C 8B 25 B9 A2 1B 05 41 8B 52 18 49 8B 04 24 4C 89 E1 FF 50 78",
    ),
    (
      0x02A7_85D5,
      "FF 90 80 00 00 00 C5 F8 28 44 24 40 49 8B 86 F8 F9 02 00 4C 8B 54 24 20 49 FF C5 C5 F8 29 04 30",
    ),
    (
      0x02A7_8668,
      "C5 F8 28 04 02 C4 C1 78 29 44 40 10 48 83 C0 10 41 8B 52 24 48 39 D1 72 D9 E9 85 00 00 00",
    ),
    (
      0x02A7_870F,
      "4C 8B 7C 24 38 4C 8B 6C 24 30 41 89 86 B8 F9 02 00 41 8B 86 F4 F9 02 00 49 8B 8E F8 F9 02 00 FF C8 \
       48 C1 E0 05 C5 F8 28 44 01 10 C4 C1 78 29 86 A0 F9 02 00 41 8B 42 14 41 89 86 C0 F9 02 00",
    ),
    (0x01FA_9248, "48 8D 0D 19 BA 8E 05 E8 EC B8 05 FE"),
    (0x0108_315F, "C7 81 30 11 00 00 00 00 00 00 C5 F8 29 81 20 11 00 00 C3"),
    (0x0108_4FB0, "83 F9 40 0F 85 F4 FE FF FF 89 F1 E8 B0 9E 64 04"),
    (
      0x0108_4FC5,
      "8B 00 48 89 F9 89 87 2C 11 00 00 C7 87 30 11 00 00 08 00 00 00",
    ),
    (0x057F_158F, "48 89 05 1A 16 13 05 C7 05 08 16 13 05 64 00 00 00"),
  ] {
    verified_rva(image, rva, code)?;
  }
  let count = verified_rva(
    image,
    0x022A_D1C0,
    "31 C0 85 D2 74 27 8B 0D E0 59 67 08 48 85 C9 74 1C 4C 8B 05 D8 59 67 08 41 39 90 2C 11 00 00 \
     74 0D 49 81 C0 40 11 00 00 48 FF C9 75 EB C3 41 8B 80 24 11 00 00 C3",
  )?;
  let point = verified_rva(
    image,
    0x022A_D200,
    "C5 F8 57 C0 48 89 D0 C5 F8 29 02 45 85 C0 74 27 8B 0D 96 59 67 08 48 85 C9 74 1C 48 8B 15 \
     8E 59 67 08 44 39 82 2C 11 00 00 74 0D 48 81 C2 40 11 00 00 48 FF C9 75 EB C3 49 63 C9 48 C1 E1 06 \
     C5 F8 28 44 0A 20 C5 F8 29 00 C3",
  )?;
  Some(GpsAssistedRouteRvas {
    provider: 0x07C3_2790,
    vtable: 0x061A_48B0,
    count,
    point,
    cache: 0x0A92_2BA8,
    cache_lock: 0x0789_4C68,
  })
}

/// The text writer used by the gamer-details worker at 0x141759120, build 1.0.2.1.
pub fn gamer_display_name_writer(image: &ImageView<'_>) -> Option<u32> {
  const RVA: u32 = 0x0175_9320;
  const BODY: &str = "56 57 48 83 EC 28 48 89 CE 48 89 D1 48 89 D7 E8 8C A3 7B 03 48 8D 4C 24 20 84 C0";
  verified_rva(image, RVA, BODY)
}

/// The text writer used by the network-record serializer at 0x144C1EED0, build 1.0.2.1.
pub fn network_record_text_writer(image: &ImageView<'_>) -> Option<u32> {
  const RVA: u32 = 0x04C1_F020;
  const BODY: &str = "56 57 48 83 EC 28 48 89 CE 48 89 D1 48 89 D7 E8 8C 46 2F 00 48 8D 4C 24 20 84 C0";
  verified_rva(image, RVA, BODY)
}

pub(crate) fn verified_rva(image: &ImageView<'_>, rva: u32, body: &str) -> Option<u32> {
  if builds::identify(image.headers())?.version != "1.0.2.1" {
    return None;
  }
  let pattern = Pattern::parse(body).expect("the verified routines' patterns are well formed");
  pattern.matches(image.slice(rva, pattern.len())?).then_some(rva)
}

pub struct NetworkGroupTextRvas {
  pub localized_writer: u32,
  pub item_builder: u32,
  pub find_property: u32,
}

/// Text and array routines used by serializer 0x144C1BF80, build 1.0.2.1.
pub fn network_group_text(image: &ImageView<'_>) -> Option<NetworkGroupTextRvas> {
  Some(NetworkGroupTextRvas {
    localized_writer: verified_rva(
      image,
      0x0323_DC10,
      "56 48 83 EC 30 48 89 CE 48 89 D1 44 89 C2 45 89 C8 E8 AA FA C8 00 48 85 C0 74",
    )?,
    item_builder: verified_rva(
      image,
      0x04C1_ACD0,
      "41 57 41 56 56 57 53 48 81 EC A0 00 00 00 48 83 3D 92 34 FB 05 00 48 89 D3 48 89 CE 0F 84",
    )?,
    find_property: verified_rva(
      image,
      0x03EC_D6D0,
      "66 85 D2 74 1C 0F B7 C2 C1 E0 03 48 8D 14 40 31 C0 44 39 01 74 0E 48 83 C1",
    )?,
  })
}

pub struct EmergentTableRvas {
  pub handler: u32,
  pub try_lock: u32,
  pub unlock: u32,
  pub lock: u32,
  pub lookup: u32,
}

pub const SCRIPT_LOCK: u32 = 0x0AAD_44E0;

pub fn script_lock_routines(image: &ImageView<'_>) -> Option<(u32, u32)> {
  let try_lock = verified_rva(
    image,
    0x054F_50F0,
    "56 57 53 48 83 EC 20 48 8B 31 65 48 8B 04 25 58 00 00 00 48 8B 00 8B 90 54 14 00 00 \
     83 FA FF 74 42 48 89 F0 48 C1 E8 20 39 C2 74 32 48 B8 00 00 00 00 FF FF FF FF 48 39 C6 \
     75 1F 48 C1 E2 20 48 FF C2 F0 48 0F B1 11 75 11 C7 41 10 01 00 00 00 B0 01",
  )?;
  let unlock = verified_rva(
    image,
    0x04D9_DAB0,
    "48 8B 01 FF 49 10 75 2A 49 B8 00 00 00 00 FF FF FF FF 44 8D 48 FF 48 89 C2 4D 09 C1 F0 4C 0F B1 09",
  )?;
  Some((try_lock, unlock))
}

pub struct SpatialQueryVolumeRvas {
  pub handler: u32,
  pub pool: u32,
  pub lookup: u32,
}

/// Build 1.0.2.1. The spatial query's binder shares the script lock with the other volume binders.
pub fn spatial_query_volumes(image: &ImageView<'_>) -> Option<SpatialQueryVolumeRvas> {
  let handler = verified_rva(
    image,
    0x0445_CFD0,
    "56 57 48 83 EC 28 83 79 10 00 48 89 CE 78 31 48 8D 3D FA 74 67 06 48 89 F9 \
     E8 52 7B BA FB 48 8B 06 48 8B 08 E8 37 BD 14 FD",
  )?;
  // Pool construction 0x141895E90 stores the capacity at +0x0C and allocates that many DWORD slot flags.
  verified_rva(
    image,
    0x0189_5F40,
    "41 89 FE 31 C9 B2 05 48 89 06 89 5E 08 89 7E 0C 48 C7 46 20 00 00 00 00 \
     4A 8D 1C B5 00 00 00 00 E8 5B 3A 73 03 41 B8 04 00 00 00",
  )?;
  // The volume lookup indexes the slot flags from the ID's high 24 bits.
  verified_rva(
    image,
    0x008B_C570,
    "8D 41 01 83 F8 02 72 3D 48 8B 15 21 BF 03 09 89 C8 C1 E8 08 4C 8B 42 28 45 8B 04 80",
  )?;
  // The typed lookup used for each filter checks the resolved object's volume type.
  let lookup = verified_rva(
    image,
    0x015A_98F0,
    "56 48 83 EC 20 E8 76 2C 31 FF 48 85 C0 74 1E 48 89 C6 48 8B 00 BA 2B C6 72 2A 48 89 F1 FF 50 08",
  )?;
  Some(SpatialQueryVolumeRvas {
    handler,
    pool: 0x098F_84A0,
    lookup,
  })
}

/// Build 1.0.2.1. Handler 0x144469A90 takes the game's script lock. The companion try-acquire at
/// 0x1454F50F0 uses the same ownership and recursion fields and returns without waiting if occupied.
pub fn indexed_emergent_table(image: &ImageView<'_>) -> Option<EmergentTableRvas> {
  let handler = verified_rva(
    image,
    0x0446_9A90,
    "56 57 48 83 EC 28 83 79 10 00 48 89 CE 78 38 48 8D 3D 3A AA 66 06 48 89 F9 \
     E8 92 B0 B9 FB 48 8B 06 4C 8B 40 10 8B 08 8B 50 08 E8 71 2C 00 00 48 8B 4E 08 \
     0F B6 C0 48 89 01 48 89 F9 48 83 C4 28 5F 5E E9 D9 3F 93 00",
  )?;
  // The worker clears a 64-byte output and indexes the selected table with an 80-byte stride.
  verified_rva(
    image,
    0x0446_C730,
    "56 57 53 48 83 EC 20 89 D0 C5 F8 57 C0 09 C8 C4 C1 7C 11 40 20 C4 C1 7C 11 00 \
     0F 88 0E 01 00 00 4C 89 C6 89 D3 C5 F8 77 E8 A3 E0 AD 00 48 85 C0 0F 84 F8 00 00 00 \
     48 89 C7 89 D8 C4 E2 79 18 15 9C A7 B5 01 48 8D 1C 80 48 C1 E3 04",
  )?;
  // The spatial search checks the key at +0xBE0, then iterates count(+4) * 80 bytes of the same table.
  verified_rva(
    image,
    0x035F_1CB0,
    "B8 FF FF FF FF 39 91 E0 0B 00 00 75 67 8B 51 04 48 85 D2 74 5F C4 C1 78 28 00 \
     C5 FA 10 0D 7E 52 9D 02 C5 FA 10 1D 1A A0 B6 02 48 C1 E2 04 45 31 C0 C5 E8 57 D2 48 8D 14 92",
  )?;
  let (try_lock, unlock) = script_lock_routines(image)?;
  Some(EmergentTableRvas {
    handler,
    lock: SCRIPT_LOCK,
    try_lock,
    unlock,
    lookup: verified_rva(
      image,
      0x04F4_A800,
      "56 57 48 83 EC 28 66 83 F9 FF 0F 84 02 01 00 00 8B 05 AA D0 29 05 85 C0 0F 84 F4 00 00 00",
    )?,
  })
}

/// The RVA of the game's frame counter, a 32-bit number one higher each frame: what `GET_FRAME_COUNT` returns. It
/// is found from that command's handler, at `handler`, which reads it through a function of its own.
pub fn frame_counter(image: &ImageView<'_>, handler: u32) -> Result<u32, VmError> {
  let code = image.slice(handler, READER_CALL_WITHIN).ok_or(VmError::NotFound)?;
  // The first call in the handler is the reader's; a byte that only looks like a call leads to code that is not it.
  (0..code.len().saturating_sub(4))
    .filter(|&at| code[at] == CALL_REL32)
    .find_map(|at| counter_read_by(image, call_target(image, handler, at)?))
    .ok_or(VmError::NotFound)
}

fn counter_read_by(image: &ImageView<'_>, reader: u32) -> Option<u32> {
  let code = image.slice(reader, 7)?;
  if code[..2] != READ_COUNTER || code[6] != RET {
    return None;
  }
  let disp = i32::from_le_bytes(code[2..6].try_into().ok()?);
  reader.checked_add(6)?.checked_add_signed(disp)
}

/// Where the `call rel32` at `at` bytes into the function at `function` leads.
fn call_target(image: &ImageView<'_>, function: u32, at: usize) -> Option<u32> {
  let code = image.slice(function, at + 5)?;
  if code[at] != CALL_REL32 {
    return None;
  }
  let rel = i32::from_le_bytes(code[at + 1..at + 5].try_into().ok()?);
  function
    .checked_add(u32::try_from(at + 5).ok()?)?
    .checked_add_signed(rel)
}
