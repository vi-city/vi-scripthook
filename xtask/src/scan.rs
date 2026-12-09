use std::{collections::HashMap, fs, path::Path};

use vi_core::{
  builds, natives,
  pe::ImageView,
  places::{Managed, Programs},
  vm,
};

use crate::Options;

const SHOWN: usize = 15;

pub fn run(options: &Options<'_>) -> Result<(), String> {
  let exe = options.path("--exe", "game_scarlett_master.exe");
  let prototypes = options.beside_workspace("--prototypes", "vi-decompiler/native-prototypes.json");

  let data = fs::read(&exe).map_err(|error| format!("{}: {error}", exe.display()))?;
  let image = ImageView::from_file(&data).map_err(|error| format!("{}: {error}", exe.display()))?;
  let headers = image.headers();
  println!("image     {}", exe.display());
  println!(
    "build     {} (stamp {:#010X}, image size {:#X})",
    builds::identify(headers).map_or("unknown", |build| build.version),
    headers.time_date_stamp,
    headers.size_of_image,
  );
  if let Some(pdb) = image.pdb_info() {
    println!("pdb       {} {}", pdb.signature(), pdb.path);
  }

  let scan = natives::scan(&image).map_err(|error| error.to_string())?;
  println!(
    "handlers  {} in {} functions, fingerprint {:016X}",
    scan.entries.len(),
    scan.functions_examined,
    scan.fingerprint(),
  );
  let found = scan
    .by_hash()
    .map_err(|hash| format!("two handlers report the hash {hash:#018X}"))?;
  report_vm(&image, &found);
  report_events(&image);
  report_animation_and_fields(&image);
  if !prototypes.exists() {
    println!("prototypes {} not found: nothing to compare with", prototypes.display());
    return Ok(());
  }
  compare(&found, &read_prototypes(&prototypes)?)
}

fn report_events(image: &ImageView<'_>) {
  let event_list = place(
    vi_core::scoped_event::routines(image)
      .map(|rvas| rvas.enumerate)
      .ok_or(vm::VmError::NotFound),
  );
  println!("events    scoped event list and category registries {event_list}");
  let writers = vi_core::scoped_event::payload::verified_writers(image);
  let dispatch = place(vi_core::scoped_event::payload::dispatch_rva(image).ok_or(vm::VmError::NotFound));
  println!(
    "events    scoped payload dispatch {dispatch}, {} verified serializers",
    writers.len()
  );

  let queue = place(
    vi_core::scoped_event::payload::typed_enqueue_rvas(image)
      .map(|(_, worker)| worker)
      .ok_or(vm::VmError::NotFound),
  );
  println!("events    typed script event queue {queue}");
  let network_events = place(
    vi_core::scoped_event::payload::network_event_rvas(image)
      .map(|(_, worker)| worker)
      .ok_or(vm::VmError::NotFound),
  );
  println!("events    network script event local queue {network_events}");
}

fn report_animation_and_fields(image: &ImageView<'_>) {
  let animation_record = place(
    vi_core::animation_record::routines(image)
      .map(|rvas| rvas.handler)
      .ok_or(vm::VmError::NotFound),
  );
  println!("animation managed record constructor {animation_record}");
  let animation_commands = if vi_core::animation_command::supported(image) {
    "verified"
  } else {
    "unavailable"
  };
  println!("animation command source and both constructors {animation_commands}");
  let animation_components = if vi_core::animation_component::supported(image) {
    "verified"
  } else {
    "unavailable"
  };
  println!("animation component owner and array writers {animation_components}");
  let field_notifications = if vi_core::script_field::supported(image) {
    "verified"
  } else {
    "unavailable"
  };
  println!("registered activity fields and notification queue {field_notifications}");
  let keyed_notifications = if vi_core::script_field::keyed_supported(image) {
    "verified"
  } else {
    "unavailable"
  };
  println!("registered livestream fields and keyed notification queue {keyed_notifications}");
  let ui_notifications = if vi_core::script_field::ui_supported(image) {
    "verified"
  } else {
    "unavailable"
  };
  println!("registered tooltip lists and UI notification queue {ui_notifications}");
  let identity_notifications = if vi_core::script_field::identity_supported(image, image.headers().image_base) {
    "verified"
  } else {
    "unavailable"
  };
  println!("field identity script and UI notifications {identity_notifications}");
}

struct Prototype {
  name: String,
  hash: u64,
  rva: u32,
}

fn read_prototypes(path: &Path) -> Result<Vec<Prototype>, String> {
  let fail = |what: &str| format!("{}: {what}", path.display());
  let text = fs::read_to_string(path).map_err(|error| fail(&error.to_string()))?;
  let root: serde_json::Value =
    serde_json::from_str(text.trim_start_matches('\u{FEFF}')).map_err(|error| fail(&error.to_string()))?;

  // Text that is not a hex number is no value: the entry it stands in is reported below.
  let hex = |text: &str| {
    text
      .strip_prefix("0x")
      .and_then(|digits| u64::from_str_radix(digits, 16).ok())
  };
  let mut prototypes = Vec::new();
  for (hash, record) in root["natives"]
    .as_object()
    .ok_or_else(|| fail("has no object of natives"))?
  {
    let rva = record["rva"].as_str().and_then(hex);
    let (Some(hash_value), Some(rva)) = (hex(hash), rva) else {
      return Err(fail(&format!("{hash}: no usable hash or rva")));
    };
    prototypes.push(Prototype {
      name: record["name"].as_str().unwrap_or("?").to_owned(),
      hash: hash_value,
      rva: rva as u32,
    });
  }
  Ok(prototypes)
}

fn compare(found: &HashMap<u64, u32>, prototypes: &[Prototype]) -> Result<(), String> {
  let mut missing = Vec::new();
  let mut moved = Vec::new();
  for entry in prototypes {
    match found.get(&entry.hash) {
      None => missing.push(format!(
        "{:#018X} {} (prototype RVA {:#010X})",
        entry.hash, entry.name, entry.rva
      )),
      Some(&rva) if rva != entry.rva => moved.push(format!(
        "{:#018X} {}: prototype RVA {:#010X}, scan {:#010X}",
        entry.hash, entry.name, entry.rva, rva
      )),
      Some(_) => {}
    }
  }
  let known: HashMap<u64, ()> = prototypes.iter().map(|entry| (entry.hash, ())).collect();
  let mut extra: Vec<_> = found.iter().filter(|(hash, _)| !known.contains_key(hash)).collect();
  extra.sort_by_key(|&(_, rva)| *rva);
  let extra: Vec<String> = extra
    .iter()
    .map(|(hash, rva)| format!("{hash:#018X} at RVA {rva:#010X}"))
    .collect();

  println!(
    "prototypes {} natives: {} agree, {} missing from the scan, {} at another address; {} scanned handlers have no prototype",
    prototypes.len(),
    prototypes.len() - missing.len() - moved.len(),
    missing.len(),
    moved.len(),
    extra.len(),
  );
  for (title, lines) in [("missing", &missing), ("moved", &moved), ("no prototype", &extra)] {
    for line in lines.iter().take(SHOWN) {
      println!("  {title}: {line}");
    }
    if lines.len() > SHOWN {
      println!("  {title}: ... and {} more", lines.len() - SHOWN);
    }
  }

  if missing.is_empty() && moved.is_empty() {
    Ok(())
  } else {
    Err("the scan disagrees with the prototypes".to_owned())
  }
}

fn place(found: Result<u32, impl std::fmt::Display>) -> String {
  found.map_or_else(|error| error.to_string(), |rva| format!("{rva:#010X}"))
}

/// Where the tick hooks the script VM, as the scripthook finds it in the game's process.
fn report_vm(image: &ImageView<'_>, found: &HashMap<u64, u32>) {
  let counter = found
    .get(&vm::GET_FRAME_COUNT)
    .ok_or(vm::VmError::NotFound)
    .and_then(|&handler| vm::frame_counter(image, handler));
  println!(
    "vm        dispatch {}, frame counter {}",
    place(vm::dispatch(image)),
    place(counter)
  );
  println!(
    "vm roots  native stack capture: the dispatcher reads the TLS array at {}",
    place(vm::native_stack_roots(image))
  );
  println!(
    "vm types  program type lookup {}, thread functions {}, entity resolver {}",
    place(vm::script_type_lookup(image)),
    place(vm::thread_vtable(image)),
    place(vm::entity_resolver(image)),
  );
  match Programs::find(image) {
    Ok(programs) => println!("programs  {programs:#010X?}"),
    Err(error) => println!("programs  {error}"),
  }
  match Managed::find(image) {
    Ok(managed) => println!("managed   {managed:#010X?}"),
    Err(error) => println!("managed   {error}"),
  }
  report_native_support(image);
}

fn report_native_support(image: &ImageView<'_>) {
  let allocator = place(vm::animation_data_allocator(image).ok_or(vm::VmError::NotFound));
  println!("vm alloc  animation data allocator {allocator}");
  if let Some(rvas) = vm::managed_array_routines(image) {
    println!(
      "vm array  value array allocator {:#010X}, write barrier {:#010X}",
      rvas.allocate, rvas.store_ref
    );
  } else {
    println!("vm array  value array allocator and write barrier unavailable");
  }
  let gps = place(
    vm::gps_request_routines(image)
      .map(|rvas| rvas.apply)
      .ok_or(vm::VmError::NotFound),
  );
  println!("gps       request binder and constructor {gps}");
  let recordings = place(
    vm::gps_recording_routines(image)
      .map(|rvas| rvas.find_slot)
      .ok_or(vm::VmError::NotFound),
  );
  println!("gps       waypoint recording lookup {recordings}");
  let cache = place(
    vm::gps_assisted_route_routines(image)
      .map(|rvas| rvas.count)
      .ok_or(vm::VmError::NotFound),
  );
  println!("gps       assisted waypoint cache {cache}");
  let emergent_table = place(
    vm::indexed_emergent_table(image)
      .map(|rvas| rvas.lookup)
      .ok_or(vm::VmError::NotFound),
  );
  println!("tables    indexed emergent entry lookup {emergent_table}");
  let script_table = place(
    vi_core::script_table::routines(image)
      .map(|rvas| rvas.component_by_hash)
      .ok_or(vm::VmError::NotFound),
  );
  println!("tables    script component page layout and lookup {script_table}");
  let query_volumes = place(
    vm::spatial_query_volumes(image)
      .map(|rvas| rvas.lookup)
      .ok_or(vm::VmError::NotFound),
  );
  println!("volumes   spatial record query lookup {query_volumes}");
  let gamer_name = place(vm::gamer_display_name_writer(image).ok_or(vm::VmError::NotFound));
  println!("vm text   gamer display name writer {gamer_name}");
  let network_text = place(vm::network_record_text_writer(image).ok_or(vm::VmError::NotFound));
  println!("vm text   network record text writer {network_text}");
  let group_text = place(
    vm::network_group_text(image)
      .map(|group| group.localized_writer)
      .ok_or(vm::VmError::NotFound),
  );
  println!("vm text   network group text routines {group_text}");
}
