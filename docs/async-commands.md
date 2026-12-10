# How async commands work

Fifty commands of the game do their work over several frames and return a task. [Async
commands](../crates/vi-js/README.md#async-commands) says how a script calls them. This says what they are in the
game, and what the scripthook does so that a promise can stand for one.

Everything said of the game here is of build 1.0.2.1.

## What the game has

The game's script VM has tasks as .NET has them: `System.Threading.Tasks.Task` is one of the VM's own types, with
.NET's `TaskStatus`, and a cancellation token comes from a `CancellationTokenSource`. A script of the game calls
`CLONE_PED_ASYNC`, gets a `Task<Ped>`, and awaits it.

Such a command takes, beside what it works on, two things a script of the scripthook has no ready answer for: the
**cancellation token**, and last the **index of the type of the task** to make. And what it returns is an object
of the VM's heap, which the VM's collector may move or free.

## The type of the task

A command is told the type of its task by an index into the types of the program of the script that calls it. It
makes the task of whatever the index names and checks nothing: given an index that names no type the game stops,
and given a type that is no task's it writes past the object it made.

The scripts are called in a thread of the scripthook's own, whose program takes its types from the library every
script of the game takes them from ([How the scripthook works](how-it-works.md#a-script-thread-of-its-own)). So
the types are there to name. Which type a command wants is in vi-decompiler's `native-tasks.tsv`, worked out from
what the game's own scripts pass each command. At the call, the scripthook finds the index its program has for the
type of that name, and passes it.

A script that gives the index itself (`_raw`) has it checked before the command sees it. It must name the VM's own
`Task` or a type that extends it, and one whose result is of the kind the command gives: a reference where it
writes a reference, a value where it writes a value.

## The token

A token is its source: in this VM, asking a `CancellationTokenSource` for its token gives the source back. So the
cell a command takes as its token is the address of a source, and cancelling the source ends the command's task as
cancelled.

The scripthook makes a source in the game for a call. A script's `AbortSignal` is given a listener that cancels it,
which is all that ties the two: the signal aborts, the source is cancelled, the game ends the task. A signal that
has aborted already throws its reason, and the command is not called. A command called with no signal is given a
source all the same, so that its task can be cancelled.

A source is an object of the VM like a task, and may be moved: its token is asked for at the moment of the call,
and never kept. The source itself is kept by the task it was made for, until that task has ended.

## Holding the task

What a command returns is the address of its task. The VM's collector frees what nothing refers to and may move
what it keeps, and an address in the scripthook's memory is nothing it knows of. In the game's own scripts, the
script that awaits a task is what keeps it. The handle the engine itself has of a task does not: it is of a kind
the collector clears once nothing else refers to the object.

So the scripthook takes a handle of the kind that holds, for every task a command returns, from the call that
returned it until the task has ended and nothing asks after it. A task held by nothing had its bytes changed
within seconds of ending. Held, it kept them.

A command with nothing to wait for may return a task of the game's own instead: one of a few that have ended
already, which the game hands to many callers. Such a task is not held. What it held when it was returned is
copied, and that is what the script is given.

## Reading it

A task has its status in one byte, .NET's `TaskStatus`: below 5 while it has not ended, 5 once it ran to its end, 6
cancelled, 7 faulted. Its result follows the two cells every task has, and is as many bytes as the task's type has
room for. Where the type is of a struct, the result is a reference to an object that holds the struct, or null.

The promise a script gets looks at its task once a tick, from a wait of the script's own timers: it is counted and
stopped with the script's other waits. When the task has ended, the result is given as a script has a value of its
kind (a `Ped`, a boolean, a number, a bigint), and a task that ended as cancelled or faulted rejects the promise.

The tick looks at every held task too. One that has ended is let go of, and one that has not ended after a minute
is told in the log, once.

## Why the thread matters

Two things an async command relies on belong to the thread it is called in.

- **The program's types.** A script whose program does not have the type a command is to make its task of gets an
  object without one, which stops the game.
- **What loads assets.** A thread of the game's pool has what asks for assets in its name, and a command that
  loads something calls through it without a check. `REQUEST_PTFX_ASSET_ASYNC`, called for an asset not yet
  loaded from a thread that had none, stopped the game.

Both are why the scripts run in a thread the game itself started, on a program made for them, and not inside
whichever of the game's threads happens to pass.

## Known limits

- A task that never ends is held for as long as the game runs, and its source with it. Nothing cancels the tasks
  of a script that is unloaded.
- A signal keeps a listener for every call it was passed to, until it aborts.
- Three commands (`getVehicleRatingsAsync`, `selectWorldEventAsync`, `getInitialRespawnDataAsync`) give a struct
  nobody has laid out yet: a script gets its cells as bigints.
