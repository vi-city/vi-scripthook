# vi-rml

[RmlUi](https://github.com/mikke89/RmlUi) drawn into a game's picture, as a Rust crate: an interface is written as
documents of RML and RCSS (RmlUi's HTML and CSS), and laid over every frame the game presents, or shown in a window
over the game's. The game shows through wherever no element is.

It is here for the scripthook, whose scripts need menus where the game has no commands that draw (`ui` in a
script); nothing in this crate knows of the game or of the scripthook.

Windows x64 only. The whole of it, RmlUi and FreeType included, adds about 2.4 MB to a program.

## What is here

- `Ui` (`src/ui.rs`): RmlUi with its documents. It draws into memory (`Ui::in_memory`, then `pixels`) or into a
  window made for it (`Ui::in_window`). Fonts and documents are loaded from files; an element is changed by its id
  (`set_inner_rml`, `set_class`). A process has one `Ui` at a time, on the thread that made it. A program that
  shows documents it did not write holds them to folders it names (`confine`): a document, and the style
  sheets, images and templates it names, are then read under those folders alone.
- `InFrame` (`src/in_frame.rs`): a `Ui` laid over the frames its own process presents, for code that runs inside
  the game. A hook on DXGI's `Present` and `Present1` (MinHook) runs on the presenting thread and lays the `Ui`'s
  newest frame over the back buffer with the game's own Direct3D 12 device, so the documents are part of the
  picture: recorded with it, and there in any kind of full screen. The `Ui` lives on a thread of its own and draws
  into three textures both devices see; the presenting thread does none of RmlUi's work and never waits. Work
  reaches the `Ui` through `InFrame::send`, which does not wait either.
- `Overlay` (`src/overlay.rs`): a `Ui` over another window. It has a thread with a window of its own, which covers
  the other's inside while that one is in front, lets every click through, and is hidden otherwise. Other threads
  work with the `Ui` through `Overlay::with`. A frame is drawn when something changed or moves, and none at rest.
- `cpp/`: the C++ half. `surface` is the DirectX 11 device and what is drawn on: a texture, a swap chain that
  Windows composes over what is behind the window (DirectComposition), or the textures of `frames`. `frames` is
  where the two threads of `InFrame` meet, and the Direct3D 12 that lays a frame over a back buffer. `vi_rml` holds
  RmlUi and gives Rust plain C functions (`cpp/vi_rml.h`, declared again in `src/ffi.rs`).
- `vendor/`: RmlUi 6.3 and FreeType 2.13.3 as git submodules, compiled from source by `build.rs`. RmlUi's own
  DirectX 11 renderer (`Backends/RmlUi_Renderer_DX11.cpp`) is used as it is.

## Not here yet

- Input: the mouse and the keyboard are not given to RmlUi, so nothing can be hovered, clicked or typed into.
- Events from a document to the program.
- Images other than uncompressed TGA, which is all RmlUi's renderer reads by itself.
- A device lost by the graphics card ends the overlay; it is not made again.
- In a game's frames: only Direct3D 12 swap chains; colours are written as they are, which is right for an
  ordinary picture and not for an HDR one; and nothing is drawn in the game's world or behind its objects
  (`docs/drawing-in-the-world.md` at the repository's root says what was found about that).
- The queue a swap chain presents with is found in the swap chain's own memory, since DXGI has no function that
  tells it (`Frames::QueueOf`): checked on Windows 11's DXGI, and by its own test wherever the tests run.

## Build

The repository's clone needs its submodules: `git clone --recursive`, or `git submodule update --init` afterwards.
The build needs the Visual Studio C++ build tools that Rust's MSVC target already asks for. No CMake.

```text
cargo test -p vi-rml --test render a     documents drawn into memory by the processor, and their pixels checked
cargo test -p vi-rml --test overlay a    an overlay over a window that is never shown
cargo test -p vi-rml --test in_frame a   a Ui laid over Direct3D 12 frames the test presents itself, and read back
```

## Try it

```text
cargo run -p vi-rml --example snapshot -- picture.png
```

draws `examples/demo/menu.rml` into memory and writes it as a picture.

```text
cargo run -p vi-rml --release --example overlay -- <part of a window's title | a process's number> [--still]
```

shows the same document over a window of another program while that window is in front: over a game, it tells
whether the overlay is seen there and what it costs. `--still` stops the one thing that moves in the document, so
that a frame is drawn only once a second.

An overlay is a window over the game's, so a program that records the game's window alone does not see it, and a
game that takes the whole screen for itself (exclusive full screen) hides it; a borderless window does not.
