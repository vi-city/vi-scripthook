# How the scripthook works

What happens between the game starting and a script's call of a command reaching the game: how the scripthook gets
into the process, how it finds the commands, and where the scripts' turn in a frame comes from.

Everything said of the game here is of build 1.0.2.1, the build the scripthook is checked against. How a structure
of the game is laid out is noted beside the code that relies on it, with how it was checked.

## Getting into the game

larp loads `xinput1_4.dll` from its own `bin` folder before it looks for the system's. The scripthook's loader is a
DLL of that name. Every export of the system's copy is forwarded to it, so the game's controllers work as before,
and the one thing the loader does of its own is load `mods\vi_scripthook.dll`. What came of that is written to
`vi_loader.log`.

Neither DLL works in `DllMain`, which Windows calls with its loader locked: each starts a thread and returns.

## Starting

On that thread the scripthook reads its settings, opens its log, and starts what does not need the game: the pipe
the desktop app and the MCP server talk to it through, the MCP server itself, and the thread that draws the
scripts' documents. Then it waits for the game's image among the modules of the process, and tells its build by the
image's headers.

No address of the game is kept for a build. Each place the scripthook needs (where the game keeps its script
programs, what makes objects of its VM, the function its hook is on) is found by the code that is there, as a
pattern of bytes with what moves from one linking of the game to the next left open. Where the code is not as
expected, the log says so and no script runs. On a build the scripthook was not checked against, the places are
found the same way and the scripts run, with a warning in the log: how the game lays out what is at those places
is taken to be as on the builds that are known.

## Finding the commands

Nothing in the executable lists the handlers of the native commands, and nothing points at them. But every handler
starts the same way: it looks at the number of arguments it was called with, and when that is negative it stores
its own 64-bit hash where the arguments would be.

```text
    cmp  dword ptr [rcx+10h], 0
    js   report
    ...
report:
    mov  rax, [rsi]
    mov  rcx, <hash>
    mov  [rax], rcx
```

So the scripthook reads the hash out of every function of that shape: those the image's exception directory
names, and the handlers that have no unwind data, at the 16-byte boundaries of the code. On build 1.0.2.1 that
finds 6,829 handlers, the same as vi-decompiler's prototypes have, and nothing else. Two handlers that report one
hash stop it: the scripts are not run on a scan that cannot be trusted.

The wrappers of the commands are generated from those prototypes, and every command they wrap must have a handler
in the scan, or the scripts are not started.

## A script thread of its own

A command of the game expects to be called by a script: on one of the game's script threads, in the name of a
thread whose program can name the types a command may be asked to make and which has what loads assets for it,
with the heap of the game's scripts the current one. So the scripthook does not borrow a script of the game's. It
puts a script program of its own into the game and has the game run a thread on it.

### The program

The program is built in memory in the format the game keeps its own in. It has one entry and two functions, and
does nothing but call the scripthook:

- The entry says that its thread is not to be paused with the game (`SET_THIS_SCRIPT_CAN_BE_PAUSED`), then names
  the function its thread is to be called with each frame. A thread of the game lives for as long as it has such a
  function: the scheduler calls it every frame, and ends the thread once a call leaves it without one. The game's
  own scripts leave that to the framework they share; this entry does it itself.
- That other function calls the scripthook, as it would call a command.

A program calls a command by where its handler is past the base of the game's image, in 32 bits, and the game's
interpreter calls whatever is there. The scripthook's DLL is nowhere near the image, so a jump to its function is
placed in free memory within those 32 bits, past the end of the image, and the program calls the jump.

The program takes its types from the library every script of the game takes the types of its tasks from, which is
what lets a script here call the [async commands](async-commands.md).

### Putting it into the game

The game loads its programs from its archives. This one it is handed in memory, as its own loading would leave it.
The pointers of the file are made real and the program is given the game's table of functions for a program. Then
the game's own functions do the rest: one finishes the placing (it finds the library the program takes from, which
must be loaded), one takes a slot of the game's store of programs for the program's number, which is the hash of
its name. The scripthook writes the program's address into that slot and becomes a holder of the program, so that
the game never frees memory that is not its own.

Those eight bytes of the slot are all the scripthook writes into the game's memory itself. Before any of it the
store is checked to be the one this build has, with a slot free. A try that got as far as the game's own steps and
failed there is not made again.

### Starting the thread

`START_NEW_SCRIPT_WITH_NAME_HASH` takes a free thread of the game's pool, gives it the program, and leaves it to
the scheduler, which runs it with the game's other script threads from then on. The command is to be called where
the game itself starts scripts: inside a thread of that pool.

To be there, the scripthook hooks one function of the script VM (MinHook): the one a script's calls of the methods
of the VM's own types go through. Every script of the game calls through it all the time, so the hook does as
little as can be done. It passes each call on untouched. Only while the scripthook's thread has not called for two
seconds or so does it look at who is calling, and when that is a thread of the pool, it starts the scripthook's
thread from inside that call. Threads seen not to be of the pool are remembered by their address, so they are not
looked at twice.

The game ends every script thread when a save is loaded, the scripthook's with them. The hook then sees that the
thread has stopped calling and starts another the same way. The scripts stand still in between, and go on with all
they held.

## The tick

Each time the game runs its script threads it runs the scripthook's, whose function calls the scripthook: that
call is the tick, the scripts' turn in the frame. It comes while the game is paused too.

In a tick, in order:

1. The scripts are told what the keyboard and the mouse did since the tick before.
2. The scripts are loaded, in the first tick or when the reload key was pressed. Otherwise the engine has its turn:
   the waits and timers that are due are resolved, and everything this made ready runs until nothing is.
   [Scripts](../crates/vi-js/README.md) says what a script sees of it.
3. What the desktop app and the MCP server asked for is done: code to run, a script to reload or turn off, a run to
   stop.
4. What the scripts asked of their documents is handed to the thread that draws them.
5. The tasks the async commands returned are looked at.

The game waits for the tick, so a script that works for long makes the game stutter. Each script has a time budget
in a tick (200 ms unless the settings say otherwise), and is stopped once it has used it.

## Calling a command

`natives.getEntityCoords(ped, true)` is an ordinary function of the engine. It looks up the command's signature,
which is data generated from vi-decompiler's prototypes, and turns each argument into the 8-byte cells the game's
VM passes: one for a number or a boolean, two for a vector or an entity, room of its own for whatever a reference
points at. Then it calls the handler the scan found, directly, with what the game's interpreter would give it:
where the argument cells are, where the result's are, and how many of each. What comes back is turned into script
values the same way.

Nothing on the way checks that the values make sense to the game. [When a call is
wrong](../crates/vi-js/README.md#when-a-call-is-wrong) says what is caught and what is not.

## Documents in the picture

A script's documents (`ui`) are drawn by RmlUi on a thread of the scripthook's own, into textures. A hook on
DXGI's `Present` lays the newest of them over the game's frame, with the game's own Direct3D 12 device, just before
the frame is shown: the documents are part of the picture, recorded with it and there in any kind of full screen.
The thread that presents the game's frames does none of the drawing and never waits for it.

## Talking to the outside

The scripthook serves a named pipe, `\\.\pipe\vi-scripthook`, open to programs of the same Windows user on this
machine. A request is one line of JSON and so is its answer. The pipe's threads answer by themselves what needs no
script thread (the status, the log), and queue the rest as jobs that the tick takes without waiting.

The [desktop app](../crates/vi-desktop/README.md) and the [MCP server](../crates/vi-mcp/README.md) are clients of
that pipe. Both are programs of their own, outside the game: neither is loaded into it.

## A guest in the process

The scripthook runs inside a process that is not its own, and keeps to a few rules there:

- The game's image is read, and written only by a hook. The hooks are MinHook's: one on the VM's function above,
  and those on DXGI for the documents.
- A function the game calls never lets a panic out into the game. A tick that panicked is logged and does not run
  again.
- A function the game calls never waits for a lock another of the game's threads may hold. Two threads that arrive
  at the tick at once do not wait for each other: the second leaves.
- The game is the person's to start and close. The scripthook never starts it, ends it or sends it input.
