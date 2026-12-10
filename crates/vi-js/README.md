# vi-js

Runs JavaScript inside the game: QuickJS, driven by the scripthook's tick, with the game's native commands as
functions.

## Writing a script

Put a `.js` file in the `scripts` folder beside `vi_scripthook.dll` (under larp, `Larp\mods\scripts`), or a folder
with a `main.js` in it. The scripts are loaded in name order during the first tick, once the game's own scripts run.

```js
// Logs where the player stands, once a second.
while (true) {
  const ped = natives.getLocalPlayerPed();
  if (ped) {
    const at = natives.getEntityCoords(ped, true);
    console.log(`player at ${at.x.toFixed(1)} ${at.y.toFixed(1)} ${at.z.toFixed(1)}`);
  }
  await wait(1000);
}
```

- A script is a module, and may use `await` at the top level.
- Each script runs in an engine of its own: its own `globalThis`, its own `Array.prototype` and the rest, its own
  share of the tick's time and its own memory, up to 64 MB. One script cannot see or spoil what another holds; what
  they share is the game. To use another script, import it (below).
- A script runs to its first `await` when it is loaded, and goes on in later ticks. A script that reaches its end is
  done.
- Scripts have their turn once a frame, inside the game's own script update. That update waits for them, so a
  script that works for long makes the game stutter.
- **F11** in the game's window reloads the scripts: every script stops where it is, with all it held, and the folder
  is loaded again as at the start, new files included. Nothing a script did to the game is undone.

## What a script sees

| Global     | What it is                                                                                         |
| ---------- | -------------------------------------------------------------------------------------------------- |
| `console`  | `log`, `info`, `warn` and `error`, written to `vi_scripthook.log`. Arguments are joined as strings. |
| `wait(ms)` | A promise that resolves in the first tick at least `ms` later, and never in the same tick.         |
| `setTimeout(fn, ms, ...args)` | Calls `fn` once, in the first tick at least `ms` later.                         |
| `setInterval(fn, ms, ...args)` | Calls `fn` every `ms`, counted from the tick of the last call: at most once a tick, and a tick that comes late is not made up for. |
| `setTick(fn)` | Calls `fn` once a tick, from the next one on. When `fn` returns a promise, as an `async` function does, the next call waits for it. |
| `clearTimeout(id)`, `clearInterval(id)`, `clearTick(id)` | Stop what the number one of the three above returned. They are one function: any of them stops any of the three. |
| `AbortController`, `AbortSignal` | As on the web: `new AbortController()` has a `signal` and aborts it with `abort(reason)`; a signal has `aborted`, `reason`, `throwIfAborted()`, `onabort` and `addEventListener("abort", fn)` with `removeEventListener`; `AbortSignal.abort(reason)`, `AbortSignal.timeout(ms)` and `AbortSignal.any(signals)` make one. |
| `natives`  | The game's commands, each a function: `natives.getEntityCoords(ped, true)`.                 |
| `Vector3`, `Vector2`, `Quaternion`, `math` | Reckoning with positions, directions and rotations: `at.add(forward.scale(5))`, `Quaternion.fromEuler(rotation).rotate(offset)`, `math.wrapAngle(angle)`. A command gives its vectors as these. See below. |
| `localStorage` | Text the script keeps under keys of its own, from one run of the game to the next: `getItem(key)` (`null` when there is none), `setItem(key, value)`, `removeItem(key)`, `clear()`, `length` and `key(index)`. Each script has its own, 1 MB of it at most. |
| `keys`     | The keyboard and the mouse's buttons: `keys.isDown(name)` (held as the tick begins), `keys.pressed(name)` and `keys.released(name)` (went down, came up since the tick before: a press counts once, however short), `keys.typed()` (the characters typed since the tick before). A key is named as on it: `F6`, `A`, `7`, `Space`, `Enter`, `Shift`, `Ctrl`, `Alt` (`LShift`, `RCtrl`…), the arrows (`Up`…), `Escape`, `Tab`, `Backspace`, `Insert`, `Delete`, `Home`, `End`, `PageUp`, `PageDown`, `CapsLock`, `Num0` to `Num9`, `NumAdd`, `Minus`, `Comma`…; a mouse button `Mouse1` (left), `Mouse2` (right), `Mouse3` (the wheel), `Mouse4`, `Mouse5`. All of it only while the game's window is in front. A name that is neither throws. |
| `mouse`    | `mouse.wheel()` (notches since the tick before, away from the person above zero), `mouse.moved()` (`{ x, y }`, how far the mouse moved since the tick before, in its own counts), `mouse.position()` (`{ x, y }` in the game's window in pixels, or `null`). |
| `ui`       | Documents shown in the game's picture, written in RML and RCSS (RmlUi's HTML and CSS): `ui.load(file)` loads one and gives its number (a file of the script's own folder, by a path from it), `ui.setContent(document, id, rml)` and `ui.setClass(document, id, name, on)` change an element by its id, `ui.setStyle(document, id, property, value)` sets one property of its own style (`left`, `120px`), `ui.show(document, visible)`, `ui.close(document)`. `ui.loadFont(file)` brings a font (`.ttf`, `.otf`) the documents then name by its family in `font-family`, beside Segoe UI, which is always there; it is asked for before the documents that use it, and stays for as long as the game runs. A script reads nothing of the machine outside its own folder: a full path, or one that leads out of the folder by `..`, a link or a junction, throws, in the same words whether the file is there or not; a script that is one file has no files, and code run on request names the files of the snippets folder. What a document names in its turn (style sheets, images) is read only under the folders the scripts are taken from and the snippets folder. What is asked is done before the next frame is drawn and not waited for: what fails then is said in the log, not thrown. A script's documents are closed with it; those of code run on request are closed when its run is stopped, and keep the run from being over until then. |

`await wait(0)` yields until the next frame, which makes `while (true) { …; await wait(0); }` a loop that runs once
a frame; `setTick(() => { … })` is the same loop with a way to stop it.

```js
const each = setTick(() => {
  if (natives.isEntityMissingOrDead(natives.getLocalPlayerPed())) clearTick(each);
});
```

A timer's function runs in the tick, like everything else: no timer is finer than a frame. A function passed to
`setTimeout` or `setInterval` that throws is logged, and the other timers go on. One passed to `setTick` that throws
is logged and not called again, as a script that throws is ended.

A promise that is rejected with nothing to take the rejection is logged as an error of the script, once the
tick has run all it had to run: one that is awaited or given a `catch` by then is no error, even where it was
rejected before it was returned, as an async function that throws at once is. One taken only in a later tick
has been logged by then.

A signal stops nothing by itself: it is for a script's own code to hand around and ask. The listeners are called
inside `abort`, in the order they were added, each once; one that throws is logged, and the others are still called.
Without a reason, a signal's `reason` is a `DOMException` named `AbortError`; that of `AbortSignal.timeout(ms)` is
one named `TimeoutError`, and comes in the first tick at least `ms` later. Until then it is a timeout of the script
like any `setTimeout`: counted with them, and code run on request is not over while it waits.

```js
// Counts the frames until F6 is pressed, for five seconds at most.
const pressed = new AbortController();
const stop = AbortSignal.any([pressed.signal, AbortSignal.timeout(5000)]);
let frames = 0;
while (!stop.aborted) {
  if (keys.pressed("F6")) pressed.abort("F6");
  frames++;
  await wait(0);
}
console.log(`${frames} frames, stopped by ${stop.reason}`);
```

`localStorage` is a script's own: no script reads what another keeps, and the runs of code on request share one
that is theirs. A key and a value are text, and what else is given is made text (`setItem("lap", 3)` keeps `"3"`);
the keys come in the order of their text. A script may keep 1 MB (1 048 576 bytes), its keys and its values
together, counted as UTF-8: a `setItem` that would make it more throws a `DOMException` named
`QuotaExceededError`, and what was kept stays. There are only the methods: `localStorage.lap` is not a key, and
setting it throws. What is kept goes by the script's name, so a script that is renamed starts with nothing.

What a script sets is there to read at once, and is written to the disk later: at the end of a tick, a second at
least after the last writing, and when the script is stopped or reloaded. A game that crashes loses what was set
since. The file is `storage.redb`, beside the scripthook's settings: a database (redb) with a table for each
script; without a scripts folder to be beside, `localStorage` throws.

```js
const runs = Number(localStorage.getItem("runs") ?? 0) + 1;
localStorage.setItem("runs", runs);
console.log(`started ${runs} times`);
```

There is nothing else.

## Vectors and rotations

A command gives a position or a direction as a `Vector3`, and takes any object with `x`, `y` and `z`: one of
these, or `{ x: 0, y: 0, z: 72 }` written out. A method gives a new value and changes none; the lanes can still be
set (`at.z += 1`).

```js
const ped = natives.getLocalPlayerPed();
const at = natives.getEntityCoords(ped, true);
const forward = Vector3.fromHeading(natives.getEntityHeadingRadians(ped));
const ahead = at.add(forward.scale(5));
console.log(`five metres ahead is ${ahead}, ${ahead.distance(at)} m away`);
```

- **`Vector3`** (`Vector2` is the same in two lanes): `new Vector3(x, y, z)`, `Vector3.from(object)`,
  `Vector3.zero`, `right`, `forward` and `up`, `Vector3.fromHeading(heading, pitch)`; `add`, `sub`, `scale`, `neg`,
  `dot`, `cross`, `length`, `lengthSquared`, `distance`, `distanceSquared`, `distance2d` (on the ground),
  `normalize`, `lerp(b, t)`, `equals(b, tolerance)`, `angleTo(b)` and `heading()`.
- **`Quaternion`**, a rotation: `Quaternion.identity`, `from(object)`, `fromHeading(heading)`,
  `fromEuler(rotation)`, `fromAxisAngle(axis, angle)`, `fromTo(from, to)` and `lookAt(direction, up)`; `mul`,
  `conjugate`, `inverse`, `normalize`, `rotate(vector)`, `right()`, `forward()`, `up()`, `toEuler()`,
  `slerp(b, t)` and `equals`.
- **`math`**, for plain numbers: `clamp`, `lerp`, `toRadians`, `toDegrees`, `wrapAngle`, `angleDifference`,
  `moveTowards`, and `toWorld(position, rotation, offset)` with `toLocal(position, rotation, point)`, where the
  rotation is a quaternion or a heading.

All of it is the game's own way of counting, checked against its commands in the running game (build 1.0.2.1):

- x is right, y is forward, z is up. Angles are radians.
- A heading turns about z from y towards -x: the heading of `(x, y)` is `atan2(-x, y)`, told from 0 up to a whole
  turn, and an entity at the heading `h` looks along `(-sin h, cos h, 0)`. `math.wrapAngle` gives an angle from
  just above minus half a turn to half a turn, as a rotation's `z` is told.
- A quaternion turns the right-handed way, and `a.mul(b)` is `b`'s turn first and then `a`'s
  (`multiplyQuaternions(a, b)`).
- Euler angles are those of `quaternionFromEulerRadians`: the roll about y is done first, then the pitch about x,
  then the yaw about z. `quaternionFromEulerAngles` is another order (the turn about x first, then y, then z), and takes radians too.
  What the `rotationOrder` of `getEntityRotation` selects was not checked.

The reckoning is in doubles and the game's in 32-bit floats: the two agree to six digits or so, not to the last.
A vector made with a lane that is no number throws a `TypeError`, as does a method that would make one from
something without the lanes (`at.add(5)`). A command that
returns a quaternion gives a plain `{ x, y, z, w }`, since the prototypes do not tell it from any four numbers:
`Quaternion.from(...)` makes it one. A vector inside a record a command gives is a `Vector3` too, though the
editor is told only of its lanes. A vector or a quaternion that passes to another script is one there.

## Scripts of several files

A script that is a folder runs its `main.js`, which imports the other files of the folder, at any depth:

```text
scripts\
  racing\              the script racing
    main.js            the file that runs
    track\layout.js
    ui\menus\pause.js
  hello.js             a script of one file
```

```js
// racing\main.js
import { lap } from "./track/layout.js";
// racing\ui\menus\pause.js
import { lap } from "../../track/layout.js";
```

- A path starts with `./` or `../`, ends in `.js`, and stays inside the script's own folder. A script of one file
  has no folder, and imports only other scripts.
- A folder without `main.js` is no script and is not loaded.
- A script named in the file `.turned-off`, one name a line (`hello.js`, `racing`), is turned off: not loaded, and
  not imported either. The desktop app and the MCP server write it (`turned_off`). It is beside the scripthook's
  settings, one list for every folder of scripts.
- The scripts are taken from the folders the scripthook's settings name (`[[scripts.folder]]`), in their order; a
  folder may give only the scripts named in its `only`. A name is one among all the folders: the first folder to
  have it is the one loaded, and the others' are said in the log (`folders`).
- Nothing else is imported: no packages, no URLs, no files of another script's folder.

### Using another script

What a script's `main.js` exports (or what a script of one file exports) is what other scripts may call:

```js
// racing\main.js
export function getLap(player) { return laps.get(player) ?? 0; }

// hud\main.js
import { getLap } from "script:racing";
console.log(`lap ${getLap(natives.getLocalPlayerPed())}`);
```

- `script:racing` is the script `racing`: a folder of that name, or else `racing.js`.
- Only functions cross, and a call of one is an ordinary call: it runs at once, inside the other script's engine,
  and returns. It takes the caller's share of the tick's time.
- What passes is a copy of data, both ways: numbers, strings, booleans, bigints, `null`, `undefined`, arrays and
  plain objects, at any depth up to 64. A function, a promise (so an `async` function's result), a symbol or an object
  that holds itself cannot be passed, and the call throws saying so. A change to a copy is not seen by the other
  script.
- A script is loaded after the scripts it imports, whatever their names. One that imports a script that does not
  load, or that is not there, does not load either, and the log says why. Scripts that import each other, in a
  circle of any length, are none of them loaded.
- Code run on request imports a script with `await import("script:racing")`.

### Names

Every command of vi-decompiler's native prototypes is there, directly on `natives`, under its name in camel case:
`GET_ENTITY_COORDS` is `natives.getEntityCoords`, `GET_GROUND_Z_AND_NORMAL_FOR_3D_COORD` is
`natives.getGroundZAndNormalFor3dCoord`. The names are the project's own, given as each command was worked out from
the game's code and its scripts, and each carries how sure it is, from 0 to 100. A name says what the command was
found to do, so some are not the ones other games' catalogs use: `GET_LOCAL_PLAYER_PED`, not `PLAYER_PED_ID`;
`SET_ENTITY_HEADING_RADIANS`, which takes radians.

A command may have aliases, other names it is known by: the name the GTA V native it stands for has
(`natives.playerPedId` is `natives.getLocalPlayerPed`), or a name an earlier version of the scripthook gave it. An
alias is the same function under another name. The declaration file marks it deprecated and points at the name to
use, since the name says what the command does here: `getEntityHeading` is `getEntityHeadingRadians`, and gives
radians. Only a command whose alias is known to mean the same has one: a GTA V name that is not on `natives` was not
matched to a command.

A few dozen commands are known only by their hash. Such a command is `natives._0x03EA8FCE23FA8479(…)`: what it takes
is worked out, what it is for is not.

No two commands share a name or an alias; were the prototypes to bring two that do, the engine would refuse to
start and say which.

### Values

| The prototype's type                        | In a script                                                          |
| ------------------------------------------- | -------------------------------------------------------------------- |
| `bool`                                      | boolean, and only a boolean                                          |
| `int8` to `int32`, `uint8` to `uint32`, `float32` | number                                                         |
| `hash32`                                    | number; a bigint is taken too                                        |
| `int64`, `uint64`, `hash64`, `cell`         | bigint; a whole number is taken too. Returned as a bigint.           |
| `vector2`, `vector3`                        | a `Vector2`, a `Vector3`; any object `{ x, y }`, `{ x, y, z }` is taken |
| `vector4`, `quaternion`                     | an object `{ x, y, z, w }`                                           |
| `keyedRecordState`                        | an object `{ first, second, flags }` of three unsigned 32-bit numbers |
| `scopedPlacement`                        | an output object `{ position, heading }` with a `Vector3` and a number |
| `volumeComponent30Data`                  | an output object `{ position, key, status }` with a `Vector3`, a number, and a boolean |
| `pedInteractionTask`                    | an output object `{ entity, guid, stateValue }` with an optional Entity, an optional GUID and a signed number |
| `interactionTargetState`               | an output object `{ entity, relativePosition, position }` with an optional Entity and two Vector3 values. The target variant determines which vector the native fills. |
| `keyedRecordData`                       | an output object `{ position, typeHash }` with a Vector3 and a 32-bit hash |
| `sharedState24`                        | an output object `{ dword0, dword4, dword8 }` with signed 32-bit fields named by byte offset |
| `worldSample`                          | an output object `{ position, angleDegrees }` with a Vector3 and an angle in degrees |
| `spatialContextPositions`              | an object `{ primary, secondary }` with two Vector3 values |
| packed DWORD records                  | a fixed-length tuple of 32-bit integers in byte order |
| `cameraStateRecord`                    | a tuple of eight float32 values in byte order |
| `skyCameraSwitchParameters`            | an object with both positions, model keys and switch options |
| `eventStartData`                       | an object with the content GUID, playthrough ID and event fields |
| `interactionActionSettings`          | an object with four DWORDs in `fields` and a `text` string or `null` |
| `vehicleManagementEventData`        | event fields and a `vehicleLabels` array of 32-bit integers |
| `uiStateEventData`                    | event fields, two arrays of 32-bit integers and a 64-bit `navigationId` |
| `linkedEntriesDescriptor`            | a descriptor identity and a linked key |
| `descriptorQueueRequest`             | a descriptor identity, mode, optional volume and four byte flags |
| `taskSlotTarget`                     | `{ mode: 0 }` to clear, `{ mode: 1, entity }` or `{ mode: 2 &#124; 3, position }` |
| `uiQueueMessage`                        | an output object `{ eventHash, detail }` with a 32-bit hash and a message-specific integer |
| Output byte buffer sized by an argument    | a `Uint8Array` whose length is the supplied capacity |
| `vmString`                                  | string                                                               |
| `managedCancellationToken`                  | an `AbortSignal`, or `null` for none                                 |
| Opaque types of two cells or more, including `ped`, `vehicle` and `entity` | a string of 16 hex digits a cell, 32 for an entity; `null` passes one that is all zero, and all zero comes back as `null` |
| `blip`, `camera`, `inventoryId`, and every other type of one cell | a string of 16 hex digits                      |

The prototypes name some three hundred types of their own: handles, identifiers, whole records of parameters. A
script only carries a value of such a type, from the command that gave it to the command that takes it, and the
declaration file gives each a type of its own (`Ped`, `Blip`, `EnterCoverParameters`): a string the editor tells
from a plain one and from the other types, so it says which is wanted where and refuses a `Vehicle` passed for a
`Ped`. A type that is another with more known of it is taken for that one too: a `Ped`, a `Vehicle` and a
`GameObject` are each an `Entity`, and go wherever an entity is taken. The other way is the script's word:
`/** @type {Ped} */ (entity)` says an entity is a ped, as it says a string kept from before is a handle. None of
this is there when the script runs: the engine passes the same strings either way. Five
of them are numbers a script counts with, and are numbers here: `playerIndex`, `typeIndex`, `spatialRegionIndex`,
`spatialRegionEntryIndex` and `entityType`.

Handles are plain strings so that two of them compare with `===` and work as keys of a `Map`. They are the game's
references as it returned them: valid for this run of the game only.

`setInteractionActionSettingsAndText` takes four 32-bit values in byte-offset order and a string without NUL
characters (or `null`). `submitVehicleManagementEvent` uses the first two labels.
`submitUiStateEvent` uses the first 64 entries of each name array. An empty array supplies no names.
Use a bigint for a navigation ID that exceeds JavaScript's safe integer range.

`submitEntityOrPositionSpatialRequest` takes an entity or a position when `entity` is `null`.
A negative `radius` selects the preset supplied in `radiusPreset`.
`trySubmitSpatialCollectionRequest` and `trySubmitSpatialVolumeLockRequest` take the same collection record.
The bridge passes the first five `groupKeys` and first sixteen `overrideKeys`. Use an empty array for no keys.
`requestVolumeLock` takes that record as `collection` along with the DWORDs at byte offsets 48 and 72.

`startShapeTestBoxWithIgnoredEntities(position, dimensions, rotation, ignoredEntities, rotationOrder, traceFlags, options)`
takes an array of Entity handles and returns a ShapeTestId for `getShapeTestResult`. Pass `[]` when no entities
should be ignored.

`taskMelee`, `taskGrapple` and their direct-entry variants accept `MeleeTaskParameters`. Pass the acting Ped
as `actor`, an Entity or `null` as `target`, and the five DWORDs from byte offsets 44 through 60 in `fields`.
The Boolean returned by the two queued forms is the handler's completion value. `inverseKinematicsPointAt` takes
the Ped and an `IkPointAtParameters` object with `targetPosition` and an optional target expressed as an Entity
or `null`.

`tryTrackKeyedLookupRecord` takes a record with a key and a position.
`canStartItemInteraction` returns `[canStart, parameters]`. Reuse the returned `cachedInteractionId` in the next
check for the same interaction.

The descriptor commands accept `descriptor: { guid, registryId }`. A nonzero `registryId` selects the registry
entry by ID. Set it to zero to select by GUID. `tryQueueDescriptorRequest` uses the volume handle from
`getVolumeIdByKey`, or `null` when the request supplies the alternative DWORD at byte offset 24.

A handle names one entity, and stops naming anything when that entity is gone. The player's ped is the case to know:
while a save loads, the game has a player ped that it then replaces, so the handle a script got in its first tick is
soon one of an entity that no longer exists. Ask for the player again when it matters, and do not keep the handle from
load time.

### Reference parameters

What a command writes through references comes back from the call. A command that has no result of its own and
writes one value returns that value. Otherwise it returns an array: its own result first, if it has one, then what
each of those parameters holds after the call, in the order of the parameters.

```js
const [minimum, maximum] = natives.getModelDimensions(model);
const [found, height] = natives.getWaterHeight({ x: 0, y: 0, z: 100 });
time = natives.addDateTimeOffsetToEpochSeconds(time, 0, 0, 24, 0, 0, 0);
```

What a script passes for a reference is its direction in the prototype:

- **`out`**, written only: the script passes nothing for it.
- **`in`**, read only: the script passes the value in the parameter's place, and nothing comes back for it.
- **`inout`**: the script passes the starting value, and what the command left comes back.
- **A raw pointer** (`nativeDataPointer`, `cString`, or a reference to a type whose size nobody knows): the command
  cannot be called from a script. Calling it throws a `TypeError`.

For `in` and `inout`, `undefined` and `null` stand for a value that is all zero.

`natives.getEntityFactionTraceInfo(entity, traceInstanceKey)` returns `[found, trace]`. A miss returns
`[false, null]`. On success, `trace` contains copied fields and an `entryIds` array. The stock host runs this
call inside a verified VM dispatch tick. A host using its own invoker must supply a managed output scope for
the bridge to call it.

`natives.tryCopyKeyedCombatContextData(entryKey)` and
`natives.tryCopyScopedCombatContextData(entryKey, contextKey)` return `[found, context]`.
A miss writes `[false, null]`. The context includes three copied DWORD arrays, and `words` gives other observed
scalar fields by their byte offsets. These calls require the array element type to be available to the active
script program.

`natives.tryGetVariantRegistryRecord24(recordId)` uses the same VM element type and returns
`[found, arrays]`. On success, `arrays` contains the three DWORD lists as `entries0`, `entries8` and `entries16`.

`natives.countOutfitCollectionItemTypes(collection, counters, flags)` copies its item list and returns it with
the updated counters as `[found, counts]`. Pass `null` for zero starting counters. A miss returns the starting
counters and an empty item list. Each item contains its outfit registry entry ID and the second DWORD at offset 4.

`natives.networkGetGamerDetails(handle)` returns `null` for an unresolved handle. A match returns
`GamerDetails` with the packed gamer handle, the display name supplied to the game's text constructor, the six
DWORDs in `words` keyed by their byte offsets, and `byte48`. The stock host captures the name on the verified
build. A custom host supplies the name with `vi_natives::capture_gamer_name` for the exact output slot during
the managed output scope.

`natives.tryGetNetworkRecordDetails(recordId)` returns `[found, details]`. The game also serializes a
record for a failed lookup, so `details` is present when `found` is false. It includes five strings passed
to the game's text writer, the sale end date as a `bigint`, and the record flags. The custom host captures the
five consecutive text slots beginning at byte offset 8 with `vi_natives::capture_native_text`.

`natives.tryGetNetworkEntryGroupDetails(groupKey, entryIndex, omitPrimaryText)` returns `[found, details]`.
The index is an unsigned 16-bit ordinal and a miss returns `[false, null]`. On a match, `primaryText` is
the four copied strings or `null` when omitted. `items` contains the copied text and scalar metadata for each
item. The stock host requires the entry element type to be available to the active script program. A custom
host uses `capture_network_group_text` for the localized writer and `with_network_group_items` around
the item builder.

`natives.playEntityScriptedAnim(entity, animationData)` takes an `AnimationData` object. Supply the
32-bit dictionary and clip hashes as `dictionary` and `clip`. The optional `blendIn` and `blendOut`
default to `0.125` and `duration` defaults to `-1`. The object's `position` and `rotation` take
`Vector3` values. The generated declarations also list the scalar fields whose names still use
their object offsets.

The stock host allocates the object in the VM and holds it through the native call. If the active
script program cannot supply the verified type, the call throws. A custom host registers
`vi_natives::set_animation_data_host` to initialize and hold the managed object through the callback.
Rust wrappers use `vi_natives::with_animation_data` to borrow it.

`natives.tryGetIndexedEmergentEntryData(tableKey, entryIndex)` returns `[found, entry]`.
Use the record ID from `tryFindNearestSpatialRecord` and an index from
`findEmergentEntryIndexAtCoords`. Both arguments must be signed 32-bit integers.
An unloaded table or index outside its current range returns `false` and a zeroed entry.
The stock host validates the index and invokes the native while holding the game's script lock.
An unavailable scope, including a busy lock, throws. A custom host registers the same contract
with `vi_natives::set_emergent_entry_scope`. Rust callers can use `vi_natives::with_emergent_entry`
to hold the selected entry through the generated wrapper.

Use `natives.copyScriptTableEntry(tableKey, index, componentHash)` to get a `Uint8Array` copy
of a registered script table component. Pass the full table key and the registered component hash
as `bigint`, and a nonnegative signed 32-bit element index. The host checks the key generations,
component presence and index while holding the script lock. It derives the copy size from the live
type descriptor and rejects records the VM traces for references. Editing the returned bytes
has no effect on the table.

`natives.copyScriptTableEntryIfAvailable` returns `null` for an expired key, missing component, or
out-of-range element. The strict form throws in those cases. Both throw if the host is unavailable
or the registered type cannot be copied as plain bytes. Rust callers can use the corresponding
functions in `vi_natives::script_table`. A custom host can register a snapshot reader with
`vi_natives::script_table::set_reader`.

`natives.submitSpatialRecordQuery({ position, radius, maxResults })` returns the request ID. Only
`position` is required. The initializer defaults to a radius of 100 and up to 100 results. This family
accepts a maximum result count from 0 to 65,535. Pass `volumeRequirements` and `volumePreferences`
to filter using existing volume handles. A preference also takes a `weight`. The engine copies the
filters into the request and the caller keeps ownership of the volumes.

The stock host verifies each volume ID under the game's script lock. A stale handle or an unavailable
scope throws before submission. For these filters a custom host registers
`vi_natives::set_spatial_volume_scope`. Rust callers can use `vi_natives::with_spatial_volumes`.

`natives.tryAdvanceScopedEntryCursor(eventCategory, cursor, capacity)` returns
`[hasMore, nextCursor, eventTypes]`. First subscribe to the event hash with
`natives.registerScriptEventSubscription(eventCategory, eventTypeHash)`. In each script tick,
prepare the list with `natives.getCurrentScriptContextIndexedValue(eventCategory)`.
It returns the number of matching slots. Categories range from 0 through 8. Start at cursor zero.
The returned `Uint32Array` contains exactly the event type IDs for this batch. A zero capacity
checks whether there is more data and leaves the cursor in place. Read each list in the same
script tick and prepare a new list after switching categories. The stock host rejects a read
unless the active game script thread prepared the list for that category in the same tick.
Rust callers use `vi_natives::scoped_event::advance_cursor`.

`natives.dispatchScopedScriptOperation(eventCategory, eventIndex)` reads a slot from the same
prepared list. It returns `[status, payload]`. A missing slot gives `[5, null]`. For a verified
layout with status zero, `payload.bytes` is an owned `Uint8Array`. A verified serializer that
returns zero without writing leaves a known untraced layout zeroed or returns `[0, null]`
when the layout is unknown. A nonzero serializer status returns with a null payload.
If the record has a managed field, `payload.reference` gives its byte offset and its value as a string, `Uint32Array`,
`BigUint64Array`, or `null`. The corresponding eight bytes in `payload.bytes` are zeroed.
The stock host handles verified layouts from the category-0 name table, verified classes
that store their event hash directly, and category-4 queued events with known untraced VM
types. It throws for an unsupported layout before invoking its serializer. When the host can
identify the event class in the game image, the error includes the category, type hash,
vtable RVA, and serializer RVA. The Rust entry point is `vi_natives::scoped_event::dispatch`.

```js
const category = 4;
const eventType = 0xA50E1864;
natives.registerScriptEventSubscription(category, eventType);

// Call in the tick where you want to read events, after the game publishes them.
function readEvents() {
  const count = natives.getCurrentScriptContextIndexedValue(category);
  for (let index = 0; index < count; index++) {
    const [status, payload] = natives.dispatchScopedScriptOperation(category, index);
    if (status === 0 && payload !== null) console.log(payload.bytes);
  }
}
```

`natives.dispatchTypedEventToTarget(eventTypeHash, payload)` queues an event in the game's
script event registry. Pass the hash of a known untraced VM record and a `Uint8Array` of exactly
that record's size. The engine copies the bytes during the call. Unsupported types and wrong
sizes throw before enqueueing. Rust callers use `vi_natives::scoped_event::enqueue`.

`natives.triggerNetworkScriptEvent(eventTypeHash, payload)` accepts an exact-size
`Uint8Array` for one of the 284 untraced event types observed in build 1.0.2.1.
That build's handler submits the event to the local script event queue and
ignores the original recipient-mask cell. Rust callers use
`vi_natives::scoped_event::trigger_network_script_event`.

`natives.createManagedAnimationRecordFromEntries(entries)` takes an array of
`{ targetHash, parameterHash, kind }` and returns an `AnimationRecord`. Each hash is an
unsigned 32-bit number and `kind` ranges from 0 through 4. The host holds the record in
the game VM while the JavaScript instance is alive. `record.isValid()` checks that its
VM reference still resolves on the script thread. Rust callers use
`vi_natives::animation_record::create`.


`natives.createAnimationCommandSource(settings?)` creates an `AnimationCommandSource`
with the game's gait defaults. An optional array of `{ slot, value }` entries applies
the corresponding gait setters in order. Slot 9 takes a two-component direction and
writes its angle. Slot 32 takes a vector and normalizes it. The other exposed slots
take scalars and use the engine's own bounds.

`natives.createAnimationDirectionCommand` and `natives.createExtendedAnimationCommand`
take that source as their second argument. Both return a rooted `AnimationCommand`.
The extended constructor takes five option bits in `flags` and three packed pairs,
each supplied as a `bigint` or a safe integer. The game copies the source when it
creates a command. The source and the returned command each have an `isValid()`
method. Rust callers use `vi_natives::animation_command::create_source` and
`AnimationCommandSource::command`.

`natives.applyAnimationComponentVectorEntries(entity, entries)` and
`natives.applyAnimationComponentFloatPairEntries(entity, entries)` write animation values
to the entity's live component. Each entry has an `index`, a `channel`, and a `value`.
The vector call takes `{ x, y, z, w }`. The float-pair call takes `{ x, y }`.
Channels 0 through 3 accept indices through 63, 31, 95, and 63, respectively.
An empty array does nothing. A nonempty call rejects a stale entity or one without
the component. Rust callers construct `PackedEntry` values and pass them to
`vi_natives::animation_component::apply`.

`natives.submitScriptFieldReference(providerKey, flag)` submits the current value of
one of the two Boolean fields on a registered `UiActivitiesDataProvider`. Use the
provider's registration key and flag index `0` or `1`. The host checks the live
provider in both the registration and subscription tables. This overload submits
a field update for the value already present. Rust callers use
`vi_natives::script_field::submit_activity_field`.

`natives.submitKeyedScriptFieldReference(providerKey, field)` notifies a
registered `UiSocialMediaLivestreamScriptedApp` subscriber about one of its two
Boolean fields (`0` or `1`) or its 32-bit `"state"` field. ClubVideo uses the
provider key `0x87BA8D29`. Rust callers use
`vi_natives::script_field::submit_livestream_field`.

`natives.submitUiFieldReference(providerKey, card)` and
`natives.submitUiFieldReferenceMode2(providerKey, card)` send the list-add and
list-remove notifications for a live `UiTooltipCardDataProvider`. GameModes
registers that provider under `0xE136B659`. Pass `"regular"` or `"sticky"` for
the card. Each call submits a notification about an existing list and reports
unavailable or mismatched providers. The UI sink can merge or discard
notifications. Rust callers use
`vi_natives::script_field::submit_tooltip_field` with a `UiListMode` and `TooltipCard`.

All four field-notification natives also accept a subscriber identity. Pass
`{ fieldHash }` with the field hash from the UI subscription, or
`{ fieldPath: [containerHash, propertyHash] }` with the path relative to the
provider. A top-level property takes a one-element path. Use the same provider
key as the subscription and call the list variants for list properties. The
game resolves the identity on its UI thread and ignores fields with no active
subscription. Rust callers use `FieldIdentity`, `FieldUpdate`, and
`vi_natives::script_field::submit_by_id`.

### Null

A parameter the prototype marks as one that may be zero takes `null`, and may be left out at the end of a call: a
string that is optional, a managed object a script has no way to make, a raw pointer.

### Async commands

Fifty commands do their work over several frames and return a task: `CLONE_PED_ASYNC`, `CREATE_VEHICLE_ASYNC`,
`REQUEST_MODEL_ASYNC`, `WAIT_FOR_CLOCK_DELAY_ASYNC`. Each takes a cancellation token and, last, the index of the
type of the task to make. A script has each of them in two forms.

**The command's own name gives a promise.** The script passes what the command takes but those two:

```js
const clone = await natives.clonePedAsync(natives.getLocalPlayerPed(), false, true, 0n, true);
await natives.waitForClockDelayAsync(1, 20000);
```

The type of the task is the one the game's own scripts pass the command, worked out for the script. The promise
gives the task's result as a script has a value of its kind: a `Ped`, a boolean, a number, a bigint. Three commands
(`getVehicleRatingsAsync`, `selectWorldEventAsync`, `getInitialRespawnDataAsync`) give a struct nobody has laid
out yet: its cells as an array of bigints, or `null` where the game gave none.

An `AbortSignal` may be passed last, and cancels the task when it aborts:

```js
const controller = new AbortController();
const waited = natives.waitForClockDelayAsync(1, 20000, controller.signal);
controller.abort("no longer needed"); // the game ends the task as cancelled, and `waited` is rejected
```

- Aborting the signal cancels the task of every command it was passed to and that has not ended, and each promise
  is rejected with the signal's reason. `AbortSignal.timeout(ms)` and `AbortSignal.any([…])` are signals like any
  other.
- A signal that has aborted already rejects the promise with its reason, and the command is not called.
- A task the game ends as cancelled with no signal aborted rejects with an `AbortError`; one it ends as faulted,
  with an `Error`.
- The promise looks at its task once a tick: the script waits as it does in `wait`.

**The name and `_raw` gives the task.** The script passes all the command takes, the signal (or `null`) in the
token's place and the index of the task's type last, as a script of the game does:

```js
const task = natives.clonePedAsync_raw(ped, false, true, 0n, true, null, taskTypeIndex);
// in a later tick
if (task.status === 5) console.log(task.cells(2));
```

- `task.status` is .NET's `TaskStatus`: below 5 while the task has not ended, 5 once it has, 6 cancelled, 7
  faulted; `null` once the task cannot be read.
- `task.cells(count)` gives the first cells of the result as bigints, zero past what the task's type has room for.
- The index is checked before the command is called, and a `TypeError` thrown for one that names no type of task,
  or a task whose result is of another kind than the command gives (a reference where it writes a value, or the
  other way round). The game itself checks nothing: given an index that names no type it stops, and given a type
  that is no task's it writes past the object it made.
- An index is the calling script's own number for a type, and the script here is the scripthook's: `-0x80000000 +
  46` is the plain `Task`, which has no result. Unless a task of another type is wanted, the command's own name is
  the one to call.

### When a call is wrong

- Too many arguments, a missing one, or one of the wrong type throws a `TypeError` before the game is called. A
  script can catch it.
- An error a script does not catch ends that script and is logged with its stack. The other scripts go on.
- A script that never yields is stopped once it has run for the tick's time budget (200 ms under the scripthook).
  The rest of that tick's work is done in the next tick.
- None of this makes a command safe. The prototype's word on what a command takes is used as it is: a wrong
  signature, or a handle to something that no longer exists, can crash the game exactly as it would from any other
  language.

## How it works

`Engine` owns a QuickJS runtime and context for each script (a realm), and one more for code run on request. It may
be used from any thread, by one at a time (rquickjs's `parallel` feature): the game runs its scripts on whichever
of its threads has the turn. The scripthook keeps the engine behind the lock of its tick. A command is called in the name of a script thread, and the scripts have one of their own: the
scripthook puts a script program of its own into the game (`host` in `vi-scripthook`) and starts a thread on it
(`own`), which the game runs with its other script threads and which calls the scripthook once a frame. That call
is the tick, so the scripts run from the moment that thread is there: once the game runs scripts of its own, and
on a build of the game the scripthook knows. A realm takes about 5 ms to make and 2 MB, most of both the 6 829
functions of `natives`.

| Module    | What it holds                                                                                        |
| --------- | ---------------------------------------------------------------------------------------------------- |
| `lib`     | `Engine`: `new(budget)`, `run(name, source, now)`, `run_dir(dir, now)`, `tick(now)`, `eval(source, name, now)` with `eval_result(id)`, `runs()` and `stop_run(id)`, and `costs(series, after, detail, now)`. |
| `scripts` | The scripts as found in the folder, the registry of those loaded, loading in the order imports ask for, and calls between scripts. |
| `realm`   | One script's engine: its runtime and context, its time budget, its memory limit.                      |
| `heap`    | The allocator an engine is given: Rust's own, counting the bytes it has handed out, which is what the engine holds. |
| `modules` | What a script may import: the resolver and loader, and the module `script:<name>` made for each script imported. |
| `turned_off` | The scripts turned off: the file `.turned-off`, read and written.                                |
| `folders` | Where the scripts are taken from: the folders in order, what each gives, and which script of a name two folders have is the one loaded. |
| `exchange`| What crosses between scripts: values copied out of one engine and into another, and `__viCall`.       |
| `eval`    | Code run on request, written in JavaScript: started in an engine of its own, its value kept as text until asked for. |
| `declare` | How a command looks to a script, in TypeScript's notation: its name and its signature.               |
| `console` | `console`, on `tracing` with the target `script`.                                                    |
| `keys`    | `keys` and `mouse`, answered from the frame the host gives before each tick (`set_frame`), with the names of the keys the host knows (`set_namer`): the scripthook reads Windows, the engine none. |
| `ui`      | `ui`: the scripts' documents, each known by a number given here, and what is asked of them handed to the host (`set_host`), which draws them, with the fonts a script brings. A script's documents are closed when its engine is dropped. |
| `timers`  | `wait`, the timeouts, the intervals and `setTick`, written in JavaScript: the timers are kept on the scripts' side, and told the time each tick. |
| `rejections` | The promises rejected with nothing to take it, kept on the scripts' side until the jobs have run, and what is left of them logged. |
| `abort`   | `AbortController` and `AbortSignal`, written in JavaScript: the engine has no `EventTarget`, so a signal has the one event `abort`. |
| `storage` | `localStorage`: each script's keys and values, read from memory and written to a table of its own in one redb database, the keys that changed together, a second apart at least. |
| `math`    | `Vector2`, `Vector3`, `Quaternion` and `math`, written in JavaScript; the vectors a command gives are made of these classes, and a value of one keeps its class when it passes to another script. |
| `bridge`  | `natives`: one function per command, all running the same `call`.                                    |
| `marshal` | Script values to VM cells and back, by kind.                                                         |
| `token`   | An `AbortSignal` as an async command's cancellation token: the source made in the game for the call, which the signal's abort cancels. |
| `tasks`   | The two forms of an async command: the promise of its task's result, with the task's type worked out, and `_raw`, which gives the task. |
| `meter`   | What the scripts cost: each one's time in every tick and the commands it calls, measured while asked for. |

**One call, in order.** `bridge::call` looks at the command's signature, which `vi-natives` carries as data
(`NATIVES`, written by `cargo xtask natives` from the same prototypes as the Rust wrappers). It converts each
argument with `marshal`, gives every reference zeroed cells of its own, builds a VM string object for every string,
lays the cells out, and calls `vi_natives::invoke`. Then it converts the result and reads the references' cells back.

**Room behind every reference.** The prototype says how many bytes a handler reads or writes behind a reference: the
script's value goes into that many whole cells, never fewer than two, and what comes back is cut to those bytes, so a
handler that writes the one byte of a `bool` is read as one byte.

**Nothing on the heap for the cells.** The cells of a call, the references' room and the lists that lay them out are
kept in place (`smallvec`) up to what nearly every command needs: a record of dozens of cells is what goes past it.
What still asks the heap for memory is the text of each string and handle a script passes, copied out of QuickJS.

**Time is passed in.** `run` and `tick` take the time of the tick as an argument, and `wait` counts from it. The
tests move time by hand.

**A tick** resolves the waits that are due and queues the timers' functions that are, then runs everything that this
made ready, until nothing is. A wait or a timer asked for during the tick is never due in it, so a tick always ends.

**A reload** is a new `Engine`. The scripthook drops the one it has, and with it every script, promise and wait, then
makes another and runs the folder again.

**The time budget** is QuickJS's interrupt handler, one for each realm: it stops a script once that script has used
its budget in the tick. The others have theirs. A tick of many scripts that each use their whole budget takes that
many budgets.

**A module `script:<name>`** is made when it is imported: one function for each function the script exports, each
calling `__viCall(name, export, ...args)`. That copies the arguments, enters the other script's realm, calls the
export there with the caller's deadline, and copies the result back. A thread inside a realm cannot enter it again,
so a call can never wait on itself; since scripts that import each other are refused, that is a safeguard only.

**Code on request** (`eval`) is the body of an async function, or a single expression whose value is the result. It
runs in a realm of its own, kept from one request to the next, with `natives`, the timers and `console`, and imports
scripts with `import()`. `eval` runs it to its
first `await` and returns a number; `eval_result` gives what it came to, once: its value as JSON text (a bigint as
`"123n"`), or what it threw. The scripthook runs what its link is asked to run this way.

**A run** is one such piece of code, with the number `eval` gave it and the name it was given, a snippet's file as a
rule. The runs share their realm, and each timer in it belongs to the run that asked for it: a tick wakes the runs
one at a time, each with a time budget of its own. A run lasts until its code has finished and no timer of it is
left. `stop_run` ends one before that: its timers go, so nothing wakes it again, and what its code comes to
afterwards is dropped. Known limit: what a run awaits that is no timer of its own, a promise another run settles,
runs in that other run's turn.

**What scripts cost** (`costs`) is measured only while it is asked for: the first asking starts it, and it stops
three seconds after the last. Until then a turn costs a script nothing more. While it is measured, each script's turn
in a tick is timed, the frame is timed from one tick to the next, and every call of a command is counted and timed
for the script whose turn it is; a function of another script is on the bill of the script that calls it. Each run
of code on request that lasts is measured like a script, apart from the others, and what every turn of a tick took
together is kept beside them, so that a run that is over, or a script that is gone, still counts in the frame it
ran in. The last 512 ticks are kept, and who asks says which tick it has already, so only the newer ones are told.
The timers are counted by kind when they are asked for. The bytes an engine holds are told for every script: each
engine's allocator (`heap`) counts what it hands out and takes back, whether anything is measured or not, so the
number is there to read and nothing is walked for it. It is what the engine has taken from the heap, which is near
what the memory limit counts and not the same: QuickJS cuts small values from blocks of 4 KB, whose free room is
held here and not counted there. The runs of code on request share an engine, whose bytes are told once, apart
from theirs, beside how many bytes an engine may hold.

## Tests

`tests/scripts.rs` runs scripts in a real engine against a stand-in for the game: an invoker that records every call,
answers with the cells the test set, and for a few commands does what their handlers do with the pointers they get.

`tests/modules.rs` loads folders of scripts written for each test: scripts of several files, imports between scripts,
the order they load in, what is refused, and the memory limit.

`tests/declare.rs` checks the declared names and signatures against the commands of the prototypes.

`tests/costs.rs` checks what is measured: the frames and the turns, the commands a script is billed for, what is
told again and what is not, when the measuring stops, and the runs of code on request: each with a bill of its own,
and stopped by its number.

`tests/abort.rs` checks `AbortController` and `AbortSignal`: the listeners and their order, the reasons, the signals
that follow others, and the timeout.

`tests/tasks.rs` checks the async commands against a stand-in that holds the tasks, names their types and makes
the sources of tokens: what a promise gives for each kind of result and when it is rejected, what the raw form
gives and which indices it refuses, and what a signal cancels.

`tests/rejections.rs` checks which rejected promises are logged: the ones nothing takes, once each, and not the
ones taken in the same turn.

`tests/storage.rs` checks `localStorage`: what is kept and read back in the next run, that each script has its
own, the limit, a script loaded again while its engine before it has not saved, and a file that is no database.

`tests/math.rs` checks the vectors, the quaternions and `math` against what the game's own commands gave for the
same values, and that a vector keeps its class between scripts.

```text
cargo test -p vi-js --test abort <filter>
cargo test -p vi-js --test math <filter>
cargo test -p vi-js --test storage <filter>
cargo test -p vi-js --test rejections <filter>
cargo test -p vi-js --test tasks <filter>
cargo test -p vi-js --test scripts <filter>
cargo test -p vi-js --test modules <filter>
cargo test -p vi-js --test declare <filter>
cargo test -p vi-js --test costs <filter>
```
