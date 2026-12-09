use crate::{
  kind::{Access, InputRecord, ManagedRecord, Param, Plain, Ret},
  names,
  tasks::Task,
};

pub struct Wrapper {
  pub hash: u64,
  /// The command's name, or `_0x…` for one known only by its hash.
  pub command: String,
  /// The other names the command is known by.
  pub aliases: Vec<String>,
  pub named: bool,
  pub confidence: Option<u8>,
  pub comment: String,
  pub function: String,
  pub params: Vec<Passed>,
  pub ret: Ret,
  /// What the command's task is of, for a command the table of tasks has.
  pub task: Option<Task>,
}

pub struct Passed {
  /// The parameter of the wrapper.
  pub name: String,
  /// The parameter as the prototypes name it.
  pub label: String,
  pub param: Param,
  pub nullable: bool,
  /// Other types extend the parameter's: it takes a value of any of them.
  pub widened: bool,
}

/// What one parameter adds to a wrapper's body. Locals start with `__`, which no parameter name does.
#[derive(Default)]
struct Passing {
  before: Vec<String>,
  cells: Vec<String>,
  after: Vec<String>,
}

fn one(cell: String) -> Passing {
  Passing {
    cells: vec![cell],
    ..Passing::default()
  }
}

fn plain_type(plain: Plain) -> String {
  match plain {
    Plain::Bool => "bool".to_owned(),
    Plain::Int { bits, signed } => format!("{}{bits}", if signed { 'i' } else { 'u' }),
    Plain::Float => "f32".to_owned(),
    Plain::Hash { wide: false } => "u32".to_owned(),
    Plain::Hash { wide: true } | Plain::Raw => "u64".to_owned(),
    Plain::Vector2 => "crate::Vector2".to_owned(),
    Plain::Vector3 => "crate::Vector3".to_owned(),
    Plain::Vector4 => "crate::Vector4".to_owned(),
    Plain::KeyedRecordState => "crate::KeyedRecordState".to_owned(),
    Plain::ScopedPlacement => "crate::ScopedPlacement".to_owned(),
    Plain::VolumeComponent30Data => "crate::VolumeComponent30Data".to_owned(),
    Plain::PedInteractionTask => "crate::PedInteractionTask".to_owned(),
    Plain::CancellationToken => "crate::CancellationToken<'_>".to_owned(),
    Plain::InteractionTargetState => "crate::InteractionTargetState".to_owned(),
    Plain::KeyedRecordData => "crate::KeyedRecordData".to_owned(),
    Plain::KeyCodeInfo => "crate::KeyCodeInfo".to_owned(),
    Plain::ScopedRecordQueryResult => "crate::ScopedRecordQueryResult".to_owned(),
    Plain::TaggedParameterRecord => "crate::TaggedParameterRecord".to_owned(),
    Plain::ScriptContextSlotFlags => "crate::ScriptContextSlotFlags".to_owned(),
    Plain::UiQueueMessage => "crate::UiQueueMessage".to_owned(),
    Plain::SharedState24 => "crate::SharedState24".to_owned(),
    Plain::SpatialContextPositions => "crate::SpatialContextPositions".to_owned(),
    Plain::CameraStateRecord => "crate::CameraStateRecord".to_owned(),
    Plain::SkyCameraSwitchParameters => "crate::SkyCameraSwitchParameters".to_owned(),
    Plain::EventStartData => "crate::EventStartData".to_owned(),
    Plain::WorldSample => "crate::WorldSample".to_owned(),
    Plain::EmergentEntryData => "crate::EmergentEntryData".to_owned(),
    Plain::ItemInteractionStartParameters => "crate::ItemInteractionStartParameters".to_owned(),
    Plain::Opaque { name, .. } | Plain::Dwords { name, .. } => format!("crate::types::{}", names::type_name(name)),
  }
}

fn param_type(passed: &Passed) -> String {
  let optional = |ty: String| {
    if passed.nullable { format!("Option<{ty}>") } else { ty }
  };
  match passed.param {
    Param::Plain(plain) if passed.widened => format!("impl Into<{}>", plain_type(plain)),
    Param::Plain(plain) => plain_type(plain),
    Param::Text => optional("&::core::ffi::CStr".to_owned()),
    Param::InputRecord(record) => {
      let nested = match record {
        InputRecord::InteractionActionSettings | InputRecord::TransportEntryParameters => "::core::ffi::CStr",
        InputRecord::VehicleManagementEventData
        | InputRecord::UiStateEventData
        | InputRecord::SpatialCollectionRequest
        | InputRecord::VolumeLockRequest => "[u32]",
        InputRecord::LinkedEntriesDescriptor
        | InputRecord::DescriptorQueueRequest
        | InputRecord::TaskSlotTarget
        | InputRecord::EntityOrPositionSpatialRequest
        | InputRecord::MeleeTaskParameters
        | InputRecord::IkPointAtParameters
        | InputRecord::TrackedLookupRecord
        | InputRecord::RenderRecordParameters
        | InputRecord::PhysicalAttachmentParameters
        | InputRecord::ObjectComponentSpatialDescriptor
        | InputRecord::ScopedRecordQueryParameters
        | InputRecord::SpatialRecordQuery
        | InputRecord::ScopedRecordOptions
        | InputRecord::SpecialAbilityParameters => {
          return format!("&crate::{record:?}");
        }
      };
      format!("&crate::{record:?}<impl AsRef<{nested}>>")
    }
    Param::ByteBufferOut { .. } => "&mut [u8]".to_owned(),
    Param::ManagedOut(ManagedRecord::CombatContext) => "&mut crate::CombatContextData".to_owned(),
    Param::ManagedOut(ManagedRecord::VariantRegistry) => "&mut crate::VariantRegistryArrays".to_owned(),
    Param::ManagedOut(ManagedRecord::OutfitCounts) => "&mut crate::OutfitCollectionCounts".to_owned(),
    Param::ManagedOut(ManagedRecord::GamerDetails) => "&mut crate::GamerDetails".to_owned(),
    Param::ManagedOut(ManagedRecord::NetworkRecordDetails) => "&mut crate::NetworkRecordDetails".to_owned(),
    Param::ManagedOut(ManagedRecord::NetworkEntryGroupDetails) => "&mut crate::NetworkEntryGroupDetails".to_owned(),
    Param::ShapeTestEntityList => "&crate::ShapeTestEntityList".to_owned(),
    Param::EntityReference => "&crate::EntityReference".to_owned(),
    Param::PackedHash32Array => "&crate::PackedHash32Array".to_owned(),
    Param::SpecialAbilitySlot => "crate::SpecialAbilitySlot".to_owned(),
    Param::ScopedRecordSlot => "crate::ScopedRecordSlot".to_owned(),
    Param::NetworkEntryIndex => "u16".to_owned(),
    Param::AnimationData => "&crate::AnimationObject<'_>".to_owned(),
    Param::GpsRequest => "&crate::GpsRequestRef<'_>".to_owned(),
    Param::Pointer { constant: true } => "*const ::core::ffi::c_void".to_owned(),
    Param::Pointer { constant: false } => "*mut ::core::ffi::c_void".to_owned(),
    Param::Reference {
      pointee,
      access: Access::In,
      ..
    } => optional(format!("&{}", plain_type(pointee))),
    Param::Reference { pointee, .. } => optional(format!("&mut {}", plain_type(pointee))),
  }
}

fn pass_plain(name: &str, local: &str, plain: Plain) -> Passing {
  match plain {
    Plain::Int { bits: 64, signed: true } => one(format!("{name} as u64")),
    Plain::Int { signed: true, .. } => one(format!("i64::from({name}) as u64")),
    Plain::Int { bits: 64, .. } | Plain::Hash { wide: true } | Plain::Raw => one(name.to_owned()),
    Plain::Bool | Plain::Int { .. } | Plain::Hash { wide: false } => one(format!("u64::from({name})")),
    Plain::Float => one(format!("u64::from({name}.to_bits())")),
    Plain::Vector2 => one(format!("{name}.to_cell()")),
    Plain::CancellationToken => one(format!("{name}.cell()")),
    Plain::Vector3
    | Plain::Vector4
    | Plain::KeyedRecordState
    | Plain::ScopedPlacement
    | Plain::VolumeComponent30Data
    | Plain::PedInteractionTask
    | Plain::InteractionTargetState
    | Plain::KeyedRecordData
    | Plain::ScriptContextSlotFlags
    | Plain::KeyCodeInfo
    | Plain::ScopedRecordQueryResult
    | Plain::TaggedParameterRecord
    | Plain::UiQueueMessage
    | Plain::SharedState24
    | Plain::SpatialContextPositions
    | Plain::CameraStateRecord
    | Plain::SkyCameraSwitchParameters
    | Plain::EventStartData
    | Plain::WorldSample
    | Plain::EmergentEntryData
    | Plain::ItemInteractionStartParameters
    | Plain::Dwords { .. } => Passing {
      before: vec![format!("let {local} = {name}.to_cells();")],
      cells: (0..plain.cells()).map(|cell| format!("{local}[{cell}]")).collect(),
      after: Vec::new(),
    },
    Plain::Opaque { cells, .. } => Passing {
      cells: (0..cells).map(|cell| format!("{name}.0[{cell}]")).collect(),
      ..Passing::default()
    },
  }
}

fn pass_text(name: &str, local: &str, nullable: bool) -> Passing {
  let (built, cell) = if nullable {
    (
      format!("{name}.map(crate::VmString::new)"),
      format!("{local}.as_ref().map_or(0, crate::VmString::as_cell)"),
    )
  } else {
    (format!("crate::VmString::new({name})"), format!("{local}.as_cell()"))
  };
  Passing {
    before: vec![format!("let {local} = {built};")],
    cells: vec![cell],
    after: Vec::new(),
  }
}

/// A boolean goes through a temporary of the 1 or 4 bytes the handler reads and writes: whatever it writes there
/// must not land in a `bool`, which holds 0 or 1 only. Script context flags use a temporary pointer cell.
fn pass_temporary(name: &str, local: &str, pointee: Plain, bytes: u32, access: Access) -> Option<Passing> {
  if pointee == Plain::ScriptContextSlotFlags {
    return Some(Passing {
      before: vec![format!("let {local} = ::core::ptr::from_mut({name});")],
      cells: vec![format!("::core::ptr::from_ref(&{local}) as u64")],
      after: Vec::new(),
    });
  }
  if pointee != Plain::Bool {
    return None;
  }
  let ty = if bytes == 1 { "u8" } else { "u32" };
  let initial = if access == Access::Out {
    "0".to_owned()
  } else {
    format!("{ty}::from(*{name})")
  };
  let after = if access == Access::In {
    Vec::new()
  } else {
    vec![format!("*{name} = {local} != 0;")]
  };
  Some(Passing {
    before: vec![format!("let mut {local}: {ty} = {initial};")],
    cells: vec![format!("&raw mut {local} as u64")],
    after,
  })
}

/// The address of the caller's own value, which is of the size the handler reads and writes: a number, or a vector,
/// whose type is the game's 16 bytes. An opaque value the handler only writes is cleared first: it may write fewer
/// bytes than the value's cells hold.
fn address(value: &str, pointee: Plain, access: Access) -> String {
  match (pointee, access) {
    (Plain::WorldSample, Access::Out) => format!("{value}.sample_ptr() as u64"),
    (Plain::TaggedParameterRecord, Access::InOut) => format!("{value}.reset_payload() as u64"),
    (Plain::Opaque { .. }, Access::In) => format!("{value}.0.as_ptr() as u64"),
    (Plain::Opaque { .. }, Access::InOut) => format!("{value}.0.as_mut_ptr() as u64"),
    (Plain::Opaque { cells, .. }, Access::Out) => {
      format!("{{ {value}.0 = [0; {cells}]; {value}.0.as_mut_ptr() as u64 }}")
    }
    (Plain::Dwords { count, .. }, Access::Out) => {
      format!("{{ {value}.0 = [0; {count}]; {value}.0.as_mut_ptr() as u64 }}")
    }
    (_, Access::In) => format!("::core::ptr::from_ref({value}) as u64"),
    _ => format!("::core::ptr::from_mut({value}) as u64"),
  }
}

fn pass(passed: &Passed, index: usize) -> Passing {
  let name = passed.name.as_str();
  let local = format!("__p{index}");
  match passed.param {
    Param::Plain(plain) if passed.widened => {
      let mut passing = pass_plain(&local, &local, plain);
      let widened = format!("let {local}: {} = {name}.into();", plain_type(plain));
      passing.before.insert(0, widened);
      passing
    }
    Param::Plain(plain) => pass_plain(name, &local, plain),
    Param::Text => pass_text(name, &local, passed.nullable),
    Param::InputRecord(_) => Passing {
      before: vec![
        format!("let {local} = {name}.prepare();"),
        format!("let {local}_cells = {local}.cells();"),
      ],
      cells: vec![format!("{local}_cells.as_ptr() as u64")],
      after: Vec::new(),
    },
    Param::ByteBufferOut { .. } => one(format!("{name}.as_mut_ptr() as u64")),
    Param::ManagedOut(ManagedRecord::OutfitCounts) => one(format!("{name}.prepare() as u64")),
    Param::ManagedOut(_) => one(format!("{name}.reset() as u64")),
    Param::ShapeTestEntityList => one(format!("{name}.as_ptr() as u64")),
    Param::EntityReference => one(format!("{name}.as_ptr() as u64")),
    Param::PackedHash32Array => one(format!("{name}.as_ptr() as u64")),
    Param::SpecialAbilitySlot | Param::ScopedRecordSlot | Param::NetworkEntryIndex => one(format!("{name} as u64")),
    Param::AnimationData | Param::GpsRequest => one(format!("{name}.as_cell()")),
    Param::Pointer { .. } => one(format!("{name} as u64")),
    Param::Reference { pointee, bytes, access } => {
      if let Some(passing) = pass_temporary(name, &local, pointee, bytes, access) {
        passing
      } else if passed.nullable {
        one(format!(
          "{name}.map_or(0, |value| {})",
          address("value", pointee, access)
        ))
      } else {
        one(address(name, pointee, access))
      }
    }
  }
}

fn ret_type(ret: Ret) -> Option<String> {
  match ret {
    Ret::Void => None,
    Ret::Plain(plain) => Some(plain_type(plain)),
  }
}

fn returned(ret: Ret) -> Option<String> {
  let Ret::Plain(plain) = ret else { return None };
  Some(match plain {
    Plain::Bool => "__ret[0] != 0".to_owned(),
    Plain::Int {
      bits: 64,
      signed: false,
    }
    | Plain::Hash { wide: true }
    | Plain::Raw => "__ret[0]".to_owned(),
    Plain::Int { .. } | Plain::Hash { wide: false } => format!("__ret[0] as {}", plain_type(plain)),
    Plain::Float => "f32::from_bits(__ret[0] as u32)".to_owned(),
    Plain::Vector2 => "crate::Vector2::from_cell(__ret[0])".to_owned(),
    Plain::Vector3
    | Plain::Vector4
    | Plain::KeyedRecordState
    | Plain::ScopedPlacement
    | Plain::VolumeComponent30Data
    | Plain::PedInteractionTask
    | Plain::InteractionTargetState
    | Plain::KeyedRecordData
    | Plain::ScriptContextSlotFlags
    | Plain::KeyCodeInfo
    | Plain::ScopedRecordQueryResult
    | Plain::TaggedParameterRecord
    | Plain::UiQueueMessage
    | Plain::SharedState24
    | Plain::SpatialContextPositions
    | Plain::CameraStateRecord
    | Plain::SkyCameraSwitchParameters
    | Plain::EventStartData
    | Plain::WorldSample
    | Plain::EmergentEntryData
    | Plain::ItemInteractionStartParameters
    | Plain::Dwords { .. } => {
      format!("{}::from_cells(__ret)", plain_type(plain))
    }
    Plain::Opaque { .. } => format!("{}(__ret)", plain_type(plain)),
    // No command returns one: `kind::ret` refuses the type.
    Plain::CancellationToken => return None,
  })
}

fn summary(wrapper: &Wrapper) -> String {
  let known = match (wrapper.named, wrapper.confidence) {
    (false, _) => format!("`0x{:016X}`, known only by its hash.", wrapper.hash),
    (true, Some(confidence)) => format!(
      "`{}` (`0x{:016X}`), name confidence {confidence} of 100.",
      wrapper.command, wrapper.hash
    ),
    (true, None) => format!("`{}` (`0x{:016X}`).", wrapper.command, wrapper.hash),
  };
  let also: Vec<String> = wrapper.aliases.iter().map(|alias| format!("`{alias}`")).collect();
  let known = if also.is_empty() {
    known
  } else {
    format!("{known} Also {}.", also.join(", "))
  };
  if wrapper.comment.is_empty() {
    known
  } else {
    format!("{known} {}", wrapper.comment)
  }
}

pub fn function(wrapper: &Wrapper) -> String {
  let passings: Vec<Passing> = wrapper
    .params
    .iter()
    .enumerate()
    .map(|(index, passed)| pass(passed, index))
    .collect();
  let cells: Vec<&str> = passings
    .iter()
    .flat_map(|passing| &passing.cells)
    .map(String::as_str)
    .collect();
  let ret_cells = match wrapper.ret {
    Ret::Void => 0,
    Ret::Plain(plain) => plain.cells(),
  };

  let mut body: Vec<String> = wrapper
    .params
    .iter()
    .filter_map(|passed| {
      let Param::ByteBufferOut { length_parameter } = passed.param else {
        return None;
      };
      Some(format!(
        "crate::ByteBufferLengthError::check({}, {}.len())?;",
        wrapper.params[length_parameter].name, passed.name
      ))
    })
    .collect();
  body.extend(passings.iter().flat_map(|passing| passing.before.clone()));
  if !cells.is_empty() {
    body.push(format!("let mut __args = [{}];", cells.join(", ")));
  }
  if ret_cells != 0 {
    body.push(format!("let mut __ret = [0u64; {ret_cells}];"));
  }
  body.push("// SAFETY: the caller's, by this function's contract.".to_owned());
  body.push(format!(
    "unsafe {{ crate::invoke(0x{:016X}, &mut {}, &mut {}) }};",
    wrapper.hash,
    if cells.is_empty() { "[]" } else { "__args" },
    if ret_cells == 0 { "[]" } else { "__ret" },
  ));
  body.extend(passings.iter().flat_map(|passing| passing.after.clone()));
  let ret = returned(wrapper.ret);
  if has_byte_buffer(wrapper) {
    body.push(format!("Ok({})", ret.as_deref().unwrap_or("()")));
  } else {
    body.extend(ret);
  }

  format!(
    "/// {}\n///\n/// # Safety\n///\n/// See the crate's documentation.\n#[inline]\npub unsafe fn {}{} {{\n  {}\n}}\n",
    summary(wrapper),
    wrapper.function,
    signature(wrapper),
    body.join("\n  "),
  )
}

fn signature(wrapper: &Wrapper) -> String {
  let params: Vec<String> = wrapper
    .params
    .iter()
    .map(|passed| format!("{}: {}", passed.name, param_type(passed)))
    .collect();
  let ret = ret_type(wrapper.ret);
  let returns = if has_byte_buffer(wrapper) {
    format!(
      " -> Result<{}, crate::ByteBufferLengthError>",
      ret.as_deref().unwrap_or("()")
    )
  } else {
    ret.map_or_else(String::new, |ty| format!(" -> {ty}"))
  };
  format!("({}){returns}", params.join(", "))
}

fn has_byte_buffer(wrapper: &Wrapper) -> bool {
  wrapper
    .params
    .iter()
    .any(|parameter| matches!(parameter.param, Param::ByteBufferOut { .. }))
}

/// The command under another name it is known by: a function that calls the wrapper, and says which name to use.
pub fn alias(wrapper: &Wrapper, alias: &str) -> String {
  let function = &wrapper.function;
  let arguments: Vec<&str> = wrapper.params.iter().map(|passed| passed.name.as_str()).collect();
  format!(
    "/// `{alias}`: another name for [`{function}`](crate::commands::{function}), the same command.\n///\n\
     /// # Safety\n///\n/// See the crate's documentation.\n\
     #[deprecated(note = \"another name for `{function}`: use that\")]\n#[inline]\n\
     pub unsafe fn {}{} {{\n  // SAFETY: the caller's, by this function's contract.\n  \
     unsafe {{ crate::commands::{function}({}) }}\n}}\n",
    names::function(alias),
    signature(wrapper),
    arguments.join(", "),
  )
}
