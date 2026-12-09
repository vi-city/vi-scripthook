//! `unsafe`: allocates and connects objects in the active VM and calls the native constructor under the script lock.

#![allow(unsafe_code)]

mod assisted_route;
mod recording;

use std::{cell::UnsafeCell, hint::black_box, mem, ptr, sync::OnceLock};

use vi_core::{
  call::{self, Handler},
  pe::ImageView,
  vm,
};
use vi_natives::{GpsDestination, GpsRequest, GpsRequestError, Vector3};
use vi_process::memory;

use crate::{
  native_scope::{self, GpsTypes},
  script_lock::ScriptLock,
};

type NewObject = unsafe extern "win64" fn(*mut usize, *const u8);
type NewArray = unsafe extern "win64" fn(*const u8, u32) -> *mut u8;
type StoreRef = unsafe extern "win64" fn(*mut usize, usize) -> u8;

struct Vm {
  lock: ScriptLock,
  manager: usize,
  recordings: Option<recording::Registry>,
  assisted_routes: Option<assisted_route::Cache>,
  new_object: NewObject,
  new_array: NewArray,
  store_ref: StoreRef,
  reset: Handler,
  merge_flags: Handler,
}

static VM: OnceLock<Vm> = OnceLock::new();

pub(crate) fn register(base: usize, image: &ImageView<'_>, apply: Option<u32>) {
  let Some(vm) = Vm::from_image(base, image, apply) else {
    tracing::warn!("GPS request routines are unavailable on this image");
    return;
  };
  if VM.set(vm).is_err() {
    tracing::warn!("the GPS request VM was registered already");
    return;
  }
  // SAFETY: with_request keeps the managed graph rooted and the script lock held through the callback.
  if let Err(error) = unsafe { vi_natives::set_gps_request_host(with_request) } {
    tracing::warn!(%error, "the GPS request host was rejected");
  }
}

impl Vm {
  fn from_image(base: usize, image: &ImageView<'_>, apply: Option<u32>) -> Option<Self> {
    let commands = vm::gps_request_routines(image).filter(|rvas| Some(rvas.apply) == apply)?;
    let array = vm::managed_array_routines(image)?;
    let allocate = vm::animation_data_allocator(image)?;
    let (try_lock, unlock) = vm::script_lock_routines(image)?;
    let at = |rva: u32| base + rva as usize;
    // SAFETY: the image checks identify each routine and its ABI in the mapped game.
    Some(unsafe {
      Self {
        lock: ScriptLock::new(at(vm::SCRIPT_LOCK), at(try_lock), at(unlock)),
        manager: at(commands.manager),
        recordings: recording::Registry::from_image(base, image),
        assisted_routes: assisted_route::Cache::from_image(base, image),
        new_object: mem::transmute::<usize, NewObject>(at(allocate)),
        new_array: mem::transmute::<usize, NewArray>(at(array.allocate)),
        store_ref: mem::transmute::<usize, StoreRef>(at(array.store_ref)),
        reset: mem::transmute::<usize, Handler>(at(commands.reset)),
        merge_flags: mem::transmute::<usize, Handler>(at(commands.merge_flags)),
      }
    })
  }
}

fn with_request(request: &GpsRequest, call: &mut dyn FnMut(u64)) -> Result<(), GpsRequestError> {
  let vm = VM.get().ok_or(GpsRequestError::Unavailable)?;
  native_scope::with_gps_types(&request.destination, |types| {
    // SAFETY: the verified descriptors are live, and the scope keeps the GC read gate and native depth active.
    unsafe { vm.run(&types, request, call) }
  })
  .ok_or(GpsRequestError::Unavailable)?
}

/// Addressable stack slot read by the VM collector while a native is active.
#[derive(Default)]
struct Root(UnsafeCell<usize>);

impl Root {
  fn slot(&self) -> u64 {
    self.0.get() as u64
  }

  fn get(&self) -> *mut u8 {
    // SAFETY: this stack slot is live and belongs to the current VM thread.
    unsafe { self.0.get().read_volatile() as *mut u8 }
  }
}

impl Vm {
  /// # Safety
  /// The native stack is visible to the current VM, and the program retains the checked descriptors.
  unsafe fn run(
    &self,
    types: &GpsTypes,
    request: &GpsRequest,
    call: &mut dyn FnMut(u64),
  ) -> Result<(), GpsRequestError> {
    let root = Root::default();
    let flags = Root::default();
    let destination = Root::default();
    // SAFETY: these stack slots are roots before the allocator may trigger a collection.
    unsafe {
      (self.new_object)(root.0.get(), types.request);
      (self.new_object)(flags.0.get(), types.flags);
      (self.new_object)(destination.0.get(), types.destination);
    }
    if [root.get(), flags.get(), destination.get()]
      .iter()
      .any(|pointer| pointer.is_null())
    {
      return Err(GpsRequestError::Unavailable);
    }
    // SAFETY: destination is the live object of the verified subtype. If it contains points, its
    // array is stored via the VM barrier before any other call.
    unsafe { self.write_destination(&destination, types.vector, &request.destination) }?;
    let _guard = self.lock.try_acquire().ok_or(GpsRequestError::Unavailable)?;
    // SAFETY: the reentrant script lock is held, and these binders take the rooted reference slots.
    unsafe {
      if let Some(custom) = request.flags {
        let cells = custom.to_cells();
        ptr::copy_nonoverlapping(cells[1..].as_ptr(), flags.get().add(8).cast::<u64>(), 7);
      } else {
        call::call(self.merge_flags, &mut [flags.slot()], &mut []);
      }
      (self.store_ref)(root.get().add(0x28).cast(), flags.get() as usize);
      call::call(self.reset, &mut [root.slot()], &mut []);
      root.get().add(8).write(request.slot);
      if let Some(style) = request.style {
        root.get().add(0x1C).cast::<u32>().write(style);
      }
      if let Some(options) = request.options {
        root.get().add(0x20).cast::<u32>().write(options);
      }
      (self.store_ref)(root.get().add(0x30).cast(), destination.get() as usize);
    }
    // SAFETY: the game publishes the GPS manager and its lock before running the script VM.
    let manager_lock = unsafe { self.manager_lock() }.ok_or(GpsRequestError::Unavailable)?;
    let _manager = manager_lock.try_acquire().ok_or(GpsRequestError::Unavailable)?;
    if let GpsDestination::WaypointRecording { recording_key, .. } = request.destination {
      let registry = self.recordings.as_ref().ok_or(GpsRequestError::Unavailable)?;
      // SAFETY: the surrounding scope holds the script and manager locks in that order and keeps the request rooted.
      unsafe { registry.with_recording(recording_key, &self.lock, || call(root.slot())) }?;
    } else {
      call(root.slot());
    }
    black_box((&root, &flags, &destination));
    Ok(())
  }

  /// # Safety
  /// The mapped build owns the active GPS manager through the current script tick.
  unsafe fn manager_lock(&self) -> Option<ScriptLock> {
    let manager = read_pointer(self.manager).filter(|manager| *manager != 0)?;
    // SAFETY: 0x142A78114 takes this same lock in the live manager the script tick uses.
    Some(unsafe { self.lock.at(manager + 0x10) })
  }

  /// # Safety
  /// The destination and vector element descriptors match the validated request's shape and are live in the VM.
  unsafe fn write_destination(
    &self,
    root: &Root,
    vector: Option<*const u8>,
    destination: &GpsDestination,
  ) -> Result<(), GpsRequestError> {
    // SAFETY: the live object has the size and reference fields of the selected type.
    unsafe {
      match destination {
        GpsDestination::Position { position, entity } => {
          let payload = root.get().add(8);
          if !payload.cast::<Vector3>().is_aligned() {
            return Err(GpsRequestError::Unavailable);
          }
          payload.cast::<[u64; 2]>().write(position.to_cells());
          payload
            .add(16)
            .cast::<[u64; 2]>()
            .write(entity.map_or([0; 2], |entity| entity.0));
        }
        GpsDestination::Blip { blip } => {
          root.get().add(8).cast::<[u32; 2]>().write([*blip, 5]);
        }
        GpsDestination::Points { points, route_option } => {
          let descriptor = vector.ok_or(GpsRequestError::Unavailable)?;
          self.write_points(
            root,
            descriptor,
            0,
            *route_option,
            points.iter().map(|point| point.to_cells()),
          )?;
        }
        GpsDestination::AssistedWaypointRecording {
          recording_key,
          route_option,
        } => {
          let descriptor = vector.ok_or(GpsRequestError::Unavailable)?;
          let cache = self.assisted_routes.as_ref().ok_or(GpsRequestError::Unavailable)?;
          let points = cache.points(*recording_key, &self.lock)?;
          self.write_points(root, descriptor, *recording_key, *route_option, points.into_iter())?;
        }
        GpsDestination::WaypointRecording {
          recording_key,
          route_option,
        } => {
          root
            .get()
            .add(8)
            .cast::<[u32; 3]>()
            .write([1, u32::from(*route_option), *recording_key]);
        }
      }
    }
    Ok(())
  }

  /// # Safety
  /// The VM graph is rooted. The descriptor describes a Vector3, and the nonempty point count fits in u32.
  unsafe fn write_points(
    &self,
    root: &Root,
    descriptor: *const u8,
    key: u32,
    route_option: bool,
    points: impl ExactSizeIterator<Item = [u64; 2]>,
  ) -> Result<(), GpsRequestError> {
    // SAFETY: the element descriptor is the verified Vector3 type of this program.
    let array = unsafe { (self.new_array)(descriptor, points.len() as u32) };
    if array.is_null() || !array.wrapping_add(40).cast::<Vector3>().is_aligned() {
      return Err(GpsRequestError::Unavailable);
    }
    // SAFETY: the array owns exactly enough 16-byte payloads at +40 for these points. Payload.Points owns
    // the mode, option, and key at +8/+12/+16 and the traced array reference at +24.
    unsafe {
      let elements = array.add(40).cast::<[u64; 2]>();
      for (index, point) in points.enumerate() {
        elements.add(index).write(point);
      }
      root
        .get()
        .add(8)
        .cast::<[u32; 3]>()
        .write([0, u32::from(route_option), key]);
      (self.store_ref)(root.get().add(0x18).cast(), array as usize);
    }
    Ok(())
  }
}

fn read_pointer(address: usize) -> Option<usize> {
  let mut bytes = [0; size_of::<usize>()];
  memory::read(address, &mut bytes).then(|| usize::from_le_bytes(bytes))
}

fn has_provider_methods(provider: usize, vtable: usize, methods: &[(usize, usize)]) -> bool {
  read_pointer(provider).and_then(read_pointer) == Some(vtable)
    && methods
      .iter()
      .all(|&(offset, target)| read_pointer(vtable + offset) == Some(target))
}
