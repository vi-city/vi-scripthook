# Drawing in the game's world: what was found

Notes from the work on markers: labels put where a place of the world is on the screen, and hidden by what stands
in front of them. The work was stopped on 2026-12-09. Nothing of it is in the scripthook, and the script that did
the simple version was taken out of vi-scripts too (it is in that repository's history: `marker`, commit
`8b51829`). This says what was learnt, so that whoever takes it up again does not start from nothing.

Everything about the game is of build 1.0.2.1 (the executable's stamp 0x6AF783D4), read in IDA at the image base
0x140000000. What was only read and never run in the game is marked **not run**.

## What a script can do today

The `marker` script put a label where a place of the world is on the screen and hid it behind obstacles. It ran
in the game and worked. It used three commands:

- `natives.getScreenCoordFromWorldCoord(position)` returns `[inPicture, x, y]`, x and y from 0 to 1 across the
  picture and down it. The handler compares them with 0 and 1 itself (image + 0x29E3070).
- `natives.startExpensiveSynchronousShapeTestLosProbe(from, to, -1, ignoredEntity, 0)` and
  `natives.getShapeTestResult(probe, false)`, which returns `[status, hit, endPosition, normal, entity]`: a probe
  from the camera (`natives.getFinalRenderedCamCoord()`) to the place. A hit that ends more than 0.75 m short of
  the place means something is in between.
- `ui.setStyle(document, id, "left" | "top", "…%")` moves the label each tick.

Its two limits are what the stopped work was about:

1. **The label trembles when the camera turns.**
2. **It is hidden as a whole, not along the edge of what covers it,** and the probe ignores the player's own ped,
   so a label behind the player shows over the player.

## The game has no commands that draw

Among the 6 829 commands there is no rectangle, line or text. The script's 2D draw list has one way in, the
function at image + 0x3C34710, which queues a sprite of a texture and nothing else; it is reached from three
sprite commands (`0x9F47B86CD5A28148`, `0x8D4DB9B0A2CE7065` and one beside them), `DRAW_BINK_MOVIE` and one
function of the game's own. A sprite
is drawn only when the texture is found by its dictionary's key and its own (image + 0x3C2B660), so a coloured
rectangle would need a plain patch of one of the game's textures, and text cannot be had at all. Hence `ui`:
documents drawn by RmlUi and laid over the frame (`crates/vi-rml`).

## Why a label trembles

The label goes through three steps, each a frame or so apart:

1. the script's tick works out where the place is on the screen;
2. vi-rml's thread lays the document out and draws it into a texture;
3. the next `Present` lays that texture over the frame the game has just drawn.

Two things were changed for it and are in the code: what the scripts ask in one tick is sent as one piece when
the tick ends (`ui::flush` in `vi-scripthook`), so a frame never shows a label with its `left` moved and its `top`
not yet; and vi-rml's Direct3D 11 device asks for priority on the graphics card (`surface.cpp`), since the game
keeps the card busy and the Ui's small frame came late by a varying amount.

What is left is the camera. The game keeps a viewport for each side of its frame, and the command above answers
by the wrong one for a picture that is laid over the frame being drawn.

### The game's viewports

- A table of viewports at image + 0xA94BBB0, 0x730 bytes each, four entries before what follows it.
- Two `int`s say which entry each side uses: at image + 0xA210D10 the update's, at image + 0xA210D14 the render
  thread's. The function at image + 0x5551A40 picks one by the calling thread's own flags (thread-local, at
  offset 0x12D8: bits 0x6 or 0x20 mean the render side). A script thread gets the update's.
- A pointer at image + 0xA94D9F0, when not null, replaces the table's entry (not looked into).
- `GET_SCREEN_COORD_FROM_WORLD_COORD` (handler at image + 0x3C0C570) goes through image + 0x3C2DD40 and
  0x29E3070 to image + 0x51FCC50, which copies the viewport (0x730 bytes) to its stack and projects with the copy:
  - image + 0x4FA0510 `(viewport, x: f32, y: f32)` sets the viewport's sub-pixel shift (two floats at +0x708, used
    when the byte at +0x714 is 1) and works its projection out again (image + 0x4FA2370). The game calls it with
    zeroes, which takes the anti-aliasing's jitter out of the answer.
  - image + 0x4F1D350 `(viewport, matrix)` builds the matrix that takes a point of the world to pixels of the
    window, from four matrices the viewport holds, at +0x00, +0x40, +0x80 and +0x200. It reads the viewport and
    writes the matrix, nothing else.
  - image + 0x4F1D2E0 applies it: `x * m[0] + y * m[1] + z * m[2] + m[3]`, each a row of four floats, then divides
    by the fourth component. The first two are pixels; the third is the depth after the divide.
  - image + 0x4FA03F0 divides the pixels by the window's size, the `int`s at image + 0x99FECF8 (width) and
    image + 0x99FECFC (height).
- The viewport also holds its frustum's planes at +0x5C0 to +0x630, which image + 0x52D3170 tests a point against
  before the projection.

### What was tried (**not run**)

A function `ui.toScreen(position)` that did the same as the game with the render side's viewport: copy the entry
the `int` at image + 0xA210D14 names, call the two functions above on the copy (both take the Windows x64 calling
convention; the copy and the matrix must sit at addresses that divide by sixteen), project, divide by the window's
size. The guess behind it: at the time of a tick the render thread is drawing the frame before, which is the one
the next `Present` shows, so its viewport is the camera the label must be placed by. It was written, built and
taken out again before it ran in the game. Which viewport holds which frame's camera at the time of a tick was
never checked; if the guess is wrong, the other index is the one.

### The way that would settle it

Place the label when the frame is laid over, on the thread that presents, by the viewport of the frame being
presented. Moving an element by redrawing the document cannot do that; it needs the labels drawn apart from the
rest of the Ui and put in place by the Direct3D 12 pass (`Frames::Draw`):

- the Ui's thread draws world-anchored documents into textures of their own (a second set beside the three the
  frame's Ui uses), and publishes with each the rectangle it holds;
- the presenting thread works out where each goes with the render side's viewport, and draws it there as its own
  quad.

That is a second RmlUi context, a second set of shared textures under the same protocol as the first, and a pass
that draws several quads. It was designed and not built.

## Hiding a label by what covers it

For a label cut along the edge of what covers it, the pass that lays the Ui over the frame must compare, pixel by
pixel, the scene's depth with the label's. The label's depth comes with the projection above. The scene's depth
is the hard part.

### What is known

- The game is the Xbox build, and larp makes every one of its Direct3D 12 calls as a real one in this process
  (`d3d12.dll`, with larp's own `bin\D3D12\D3D12Core.dll`), presented through `dxgi.dll`. The hook on `Present`
  relies on the same.
- larp's upscaler is one of `default, off, dlss, fsr, dittosr`. With `off` the title uses its own upscaler and
  temporal anti-aliasing and renders at two thirds of the output's size. With the others the title runs its
  FidelityFX path instead, and larp hands the frame to the upscaler chosen. The render size is a part of the
  output's (quality: 0.667, to a multiple of 16; 1712x960 for 2560x1440).
- larp's log (`Larp\logs\play.log`) says of the title's FidelityFX context: `flags=0x29 hdr=true
  depth_inverted=true auto_exposure=true`. So the title's depth is inverted, near is 1 and far is 0, and it draws
  in HDR. Taken from larp's word, not checked in the executable.
- With `upscaler=fsr`, larp calls `ffxDispatch` of `bin\fsr\amd_fidelityfx_loader_dx12.dll` (which exports
  `ffxCreateContext`, `ffxDestroyContext`, `ffxConfigure`, `ffxQuery`, `ffxDispatch`, the API of FidelityFX SDK
  1.1) once a frame with a `ffxDispatchDescUpscale` (type 0x00010001): the command list being recorded, the
  colour, the depth and the motion vectors as `ID3D12Resource`s with their states, the render size, the jitter,
  and the camera's near, far and field of view.

### The two ways, and why neither was built

- **The upscaler's dispatch.** A hook on `ffxDispatch` gets the depth buffer handed to it, with its state, in a
  command list a copy can be recorded into. Exact and small. Rejected: it works only while FSR is the upscaler;
  with `off` FidelityFX is not called at all, and DLSS goes through NGX, another interface.
- **Direct3D 12 itself.** Hooks on the command lists (depth-stencil views made and bound, clears, draws, resource
  barriers) find the depth-stencil the scene was drawn with, whatever the upscaler: what generic depth add-ons
  such as ReShade's do. It is a guess each frame (the scene's buffer among shadow maps and the rest, by size and
  number of draws), the copy must be taken where the resource's state is known, and the hooks sit on every draw
  the game makes. Begun and stopped before any code.

With either, the pass would take the depth copy as a second texture and, for each label, a rectangle and a depth,
and discard the label's pixels where the scene is nearer. Whether the depth from the viewport's matrix is in the
same space as the depth buffer's values was not checked.

## How others draw

- ScriptHook VI lays its menu over the frame from hooks on DXGI's `Present`, with Dear ImGui's Direct3D 12 backend.
- ViceHook, which the Kerosene menu runs on, draws into a see-through window of its own over the game's. That
  window is not in a recording of the game's window, and an exclusive full screen hides it.
- vi-rml does the first: `crates/vi-rml/README.md`.

## Places in the code

- `crates/vi-rml/cpp/frames.cpp`: the Direct3D 12 pass, the textures two devices share, and how the swap chain's
  command queue is found (`Frames::QueueOf`).
- `crates/vi-scripthook/src/ui.rs`: the scripts' documents, and the tick's requests sent as one piece.
- vi-scripts, commit `8b51829`: the `marker` script, since removed.
