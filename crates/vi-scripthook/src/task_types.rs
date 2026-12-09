//! The types of tasks the scripts' commands can be told to make. An async command is told the type of its task by
//! an index into the types of the script that calls it, which is the scripthook's own (`own`), and makes the task
//! of whatever the index names without a check (build 1.0.2.1, 0x192D3C0): so the index is worked out here from
//! the type's name, and an index a script gives is looked up here before the command sees it.

use parking_lot::Mutex;
use vi_natives::{PLAIN_TASK, TaskType};

use crate::{context::Program, managed};

/// The number of `System.Threading.Tasks.Task` among the VM's own types.
const TASK: usize = 46;

/// The program of the scripthook's script thread.
static PROGRAM: Mutex<Option<Program>> = Mutex::new(None);

/// Names the program the scripts' commands are called in: `None` while the scripthook has no thread.
pub fn called_in(program: Option<Program>) {
  *PROGRAM.lock() = program;
}

/// The index by which that program names the type whose name has this hash.
pub fn index(hash: u64) -> Option<i32> {
  let program = (*PROGRAM.lock())?;
  i32::try_from(program.type_index(hash)?).ok()
}

/// What the type of this index is, where it is a task's: the VM's own `Task`, or a type of the program that
/// extends it.
pub fn of(index: i32) -> Option<TaskType> {
  if index == PLAIN_TASK {
    return Some(TaskType {
      result_is_reference: false,
    });
  }
  let program = (*PROGRAM.lock())?;
  let result_is_reference = program.task_type(u32::try_from(index).ok()?, managed::own_type(TASK)?)?;
  Some(TaskType { result_is_reference })
}
