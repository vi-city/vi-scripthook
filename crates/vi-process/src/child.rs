//! A program this process starts and that must not outlive it.
//!
//! `unsafe`: the job object is the Windows API's.

#![allow(unsafe_code)]

use std::{
  ffi::c_void,
  io, mem,
  os::windows::{io::AsRawHandle, process::CommandExt},
  process::Command,
  ptr,
  sync::OnceLock,
};

use windows_sys::Win32::System::{
  JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
  },
  Threading::CREATE_NO_WINDOW,
};

/// The job the children are put in, as the address its handle is. The handle is never closed: Windows closes it
/// when this process ends, however it ends, and with the job's last handle go the processes in it.
static JOB: OnceLock<usize> = OnceLock::new();

fn job() -> io::Result<usize> {
  if let Some(&job) = JOB.get() {
    return Ok(job);
  }
  // SAFETY: no security attributes and no name are passed.
  let job = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
  if job.is_null() {
    return Err(io::Error::last_os_error());
  }
  // SAFETY: all zero is this structure with no limit set.
  let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { mem::zeroed() };
  limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
  let size = mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32;
  // SAFETY: the pointer is to a structure of the class and the size named.
  let set = unsafe {
    SetInformationJobObject(
      job,
      JobObjectExtendedLimitInformation,
      (&raw const limits).cast::<c_void>(),
      size,
    )
  };
  if set == 0 {
    return Err(io::Error::last_os_error());
  }
  // Two threads here at once make a job each; the one that is not kept holds no process and costs a handle.
  Ok(*JOB.get_or_init(|| job as usize))
}

/// Starts `command` without a window, as a process that Windows ends when this one does. Returns its process id.
pub fn spawn_bound(command: &mut Command) -> io::Result<u32> {
  let job = job()?;
  let mut child = command.creation_flags(CREATE_NO_WINDOW).spawn()?;
  // SAFETY: both handles are open: the job's for good, the child's until `child` is dropped.
  let assigned = unsafe { AssignProcessToJobObject(job as *mut c_void, child.as_raw_handle()) };
  if assigned == 0 {
    let error = io::Error::last_os_error();
    // Outside the job it would be left behind: it goes now. If it is gone already, so much the better.
    let _ = child.kill();
    return Err(error);
  }
  Ok(child.id())
}
