//! The task an async command returns, as a host of the wrappers holds one, and the index by which a command is
//! told the type of the task to make.
//!
//! What a command returns is the address of an object of the game, which the game may move or free: it is nothing
//! to keep. The host holds the object from the call that returned it, and what is asked of the task is asked of
//! the host.
//!
//! A command makes its task of whatever type the index names, and checks nothing: an index that names no type, or
//! a type that is no task's, has the game write where it must not (build 1.0.2.1, 0x192D3C0 and 0xBCCB60). So an
//! index is taken from [`type_index`], or checked with [`type_of`] first.

use std::{
  fmt,
  sync::{Arc, OnceLock},
};

use crate::signature::TaskOf;

/// The index of the VM's own `Task`, which has no result: its type 46, with the bit that says so.
pub const PLAIN_TASK: i32 = 0x8000_002Eu32 as i32;

/// What a task's result refers to, for a task whose result is a reference to an object that holds a struct.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Boxed {
  Null,
  /// The struct's bytes, in whole cells.
  Cells(Vec<u64>),
}

/// A task as the host holds it.
pub trait HeldTask: Send + Sync {
  /// .NET's `TaskStatus`: below 5 while the task has not ended, 5 once it has, 6 cancelled, 7 faulted. `None` where
  /// the task can no longer be read.
  fn status(&self) -> Option<u8>;
  /// Copies the first cells of the result, zero past what the task's type has room for. `false` where the task can
  /// no longer be read.
  fn result(&self, cells: &mut [u64]) -> bool;
  /// What the result refers to. `None` where it cannot be read.
  fn boxed(&self) -> Option<Boxed>;
}

/// What is known of a type a program names by an index, where it is a task's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskType {
  /// The result is a reference, which the game's collector follows: such a type is for the commands whose result
  /// is one, and for no other.
  pub result_is_reference: bool,
}

/// What a host does for the tasks.
#[derive(Clone, Copy)]
pub struct TaskHost {
  /// The task a command has just returned, by the cell it returned.
  pub adopt: fn(u64) -> Option<Arc<dyn HeldTask>>,
  /// The index by which the script the commands are called in names the type of this hash.
  pub type_index: fn(u64) -> Option<i32>,
  /// What the type of this index is, where it is a task's.
  pub type_of: fn(i32) -> Option<TaskType>,
}

static HOST: OnceLock<TaskHost> = OnceLock::new();

#[derive(Debug, PartialEq, Eq)]
pub struct TasksAlreadySet;

impl fmt::Display for TasksAlreadySet {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("what holds the tasks is set already")
  }
}

impl std::error::Error for TasksAlreadySet {}

/// Tells the wrappers who holds the tasks. The host does this once; without it no task is held and no type named.
pub fn set_tasks(host: TaskHost) -> Result<(), TasksAlreadySet> {
  HOST.set(host).map_err(|_| TasksAlreadySet)
}

/// The task a command has just returned as `cell`, held. Asked for right after the call, where the wrapper was
/// called. `None` where there is no host, or the command returned no task.
pub fn adopt(cell: u64) -> Option<Arc<dyn HeldTask>> {
  (HOST.get()?.adopt)(cell)
}

/// The index a command is told the type of its task by, for a task of this kind. `None` where the script the
/// commands are called in cannot name the type.
pub fn type_index(of: TaskOf) -> Option<i32> {
  if of == TaskOf::Nothing {
    return Some(PLAIN_TASK);
  }
  let (_, hash) = crate::TASK_TYPES.iter().find(|(kind, _)| *kind == of)?;
  (HOST.get()?.type_index)(*hash)
}

/// What the type of this index is. `None` where it is no task's: a command must not be given such an index.
pub fn type_of(index: i32) -> Option<TaskType> {
  (HOST.get()?.type_of)(index)
}
