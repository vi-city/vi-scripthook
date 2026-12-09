//! `unsafe`: borrows a live game recording while holding its streaming lock.

#![allow(unsafe_code)]

use std::mem;

use vi_core::{pe::ImageView, vm};
use vi_natives::{GpsRequestError, Vector3};
use vi_process::memory;

use crate::script_lock::ScriptLock;

type FindSlot = unsafe extern "win64" fn(u32) -> i16;

/// The live slot table and the version-specific GPS provider that reads it.
pub(super) struct Registry {
  provider: usize,
  vtable: usize,
  find_recording: usize,
  find_slot: FindSlot,
  slots: usize,
}

impl Registry {
  pub(super) fn from_image(base: usize, image: &ImageView<'_>) -> Option<Self> {
    let rvas = vm::gps_recording_routines(image)?;
    // SAFETY: the image checks verify the bounded lookup and its ABI.
    let find_slot = unsafe { mem::transmute::<usize, FindSlot>(base + rvas.find_slot as usize) };
    Some(Self {
      provider: base + rvas.provider as usize,
      vtable: base + rvas.vtable as usize,
      find_recording: base + rvas.find_recording as usize,
      find_slot,
      slots: base + rvas.slots as usize,
    })
  }

  /// # Safety
  /// The caller holds the global script lock and GPS manager lock. The verified game image is mapped. The callback
  /// passes the same key to the GPS binder before releasing either lock.
  pub(super) unsafe fn with_recording<T>(
    &self,
    key: u32,
    lock_type: &ScriptLock,
    call: impl FnOnce() -> T,
  ) -> Result<T, GpsRequestError> {
    let unavailable = GpsRequestError::RecordingUnavailable(key);
    // SAFETY: registration verified this fixed-size table lookup. The script lock serializes key registration.
    let index = usize::try_from(unsafe { (self.find_slot)(key) }).map_err(|_| unavailable)?;
    if index >= 150 {
      return Err(unavailable);
    }
    let slot = self.slots + index * 72;
    // SAFETY: 0x141A36BF0 initializes this slot lock and 0x14294EE70 uses it before freeing the recording.
    let lock = unsafe { lock_type.at(slot + 0x28) };
    let _guard = lock.try_acquire().ok_or(unavailable)?;
    // SAFETY: the slot is in bounds, and both the script lock and its streaming lock are held.
    if !unsafe { self.valid_recording(slot, key) } {
      return Err(unavailable);
    }
    Ok(call())
  }

  /// # Safety
  /// This slot is live within the verified table. The current thread holds both locks.
  unsafe fn valid_recording(&self, slot: usize, key: u32) -> bool {
    // The game's provider is published during startup. Confirm the virtual call still has the verified target.
    let mut provider = [0; size_of::<usize>()];
    let mut vtable = [0; size_of::<usize>()];
    if !memory::read(self.provider, &mut provider) {
      return false;
    }
    let provider = usize::from_le_bytes(provider);
    if provider == 0 || !memory::read(provider, &mut vtable) || usize::from_le_bytes(vtable) != self.vtable {
      return false;
    }
    // SAFETY: the table's slot +0x58 and the locked recording slot are live. The loaded check
    // at 0x141CA4790 tests the pointer and the request field at +0x14.
    let mut request = [0; size_of::<u32>()];
    if !memory::read(slot + 0x14, &mut request) || u32::from_le_bytes(request) == 0 {
      return false;
    }
    let recording = unsafe {
      if ((self.vtable + 0x58) as *const usize).read() != self.find_recording || (slot as *const u32).read() != key {
        return false;
      }
      ((slot + 8) as *const *const u8).read()
    };
    if recording.is_null() {
      return false;
    }
    // SAFETY: the locked slot retains this native recording. 0x142A786E0 reads the point storage
    // with aligned loads at an 80-byte stride, and 0x142A7843E reads the count at +8.
    let (points, count) = unsafe {
      (
        recording.cast::<*const Vector3>().read(),
        recording.add(8).cast::<u16>().read(),
      )
    };
    count != 0 && !points.is_null() && points.is_aligned()
  }
}

#[cfg(test)]
mod tests {
  use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

  use vi_natives::{GpsRequestError, Vector3};

  use super::Registry;
  use crate::{native_scope::during_tick, script_lock::ScriptLock};

  const KEY: u32 = 7;
  static LOCKED: AtomicU32 = AtomicU32::new(0);

  unsafe extern "win64" fn find_slot(key: u32) -> i16 {
    if key == KEY { 0 } else { -1 }
  }

  unsafe extern "win64" fn try_lock(_: usize) -> u8 {
    u8::from(LOCKED.compare_exchange(0, 1, Relaxed, Relaxed).is_ok())
  }

  unsafe extern "win64" fn unlock(_: usize) {
    assert_eq!(LOCKED.swap(0, Relaxed), 1);
  }

  #[test]
  fn checks_liveness_and_keeps_the_recording_locked_through_the_call() {
    let vector = Vector3::new(1.0, 2.0, 3.0);
    let mut recording = [&raw const vector as u64, 1];
    let mut slots = [u64::from(KEY), recording.as_ptr() as u64, 1 << 32, 0, 0, 0, 0, 0, 0];
    let mut vtable = [0usize; 12];
    vtable[11] = 0x1234;
    let provider = vtable.as_ptr() as usize;
    let provider_ptr = &raw const provider as usize;
    let registry = Registry {
      provider: &raw const provider_ptr as usize,
      vtable: provider,
      find_recording: vtable[11],
      find_slot,
      slots: slots.as_ptr() as usize,
    };
    // SAFETY: the stand-in routines only access the test's lock counter.
    let lock = unsafe { ScriptLock::new(0, try_lock as *const () as usize, unlock as *const () as usize) };
    during_tick(|| {
      // SAFETY: the stand-in keeps the slot, provider, and buffers live, with no concurrent access.
      let run = |key| unsafe { registry.with_recording(key, &lock, || LOCKED.load(Relaxed)) };
      assert_eq!(run(KEY), Ok(1));
      assert_eq!(LOCKED.load(Relaxed), 0);
      assert_eq!(run(KEY + 1), Err(GpsRequestError::RecordingUnavailable(KEY + 1)));
      recording[1] = 0;
      std::hint::black_box(&recording);
      assert_eq!(run(KEY), Err(GpsRequestError::RecordingUnavailable(KEY)));
      assert_eq!(LOCKED.load(Relaxed), 0);
      recording[1] = 1;
      slots[2] = 0;
      std::hint::black_box((&recording, &slots));
      assert_eq!(run(KEY), Err(GpsRequestError::RecordingUnavailable(KEY)));
      LOCKED.store(1, Relaxed);
      assert_eq!(run(KEY), Err(GpsRequestError::RecordingUnavailable(KEY)));
      assert_eq!(LOCKED.swap(0, Relaxed), 1);
    });
  }
}
