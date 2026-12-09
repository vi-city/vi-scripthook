# vi-desktop

A desktop app to write JavaScript for the running game: snippets, run once with Ctrl+Enter, and the scripts of
`scripts\`, reloaded one at a time, turned off and on. What a run returned and what the scripts log show in its
console; the Resources tab shows what each costs a frame.

The design it follows is `design/codeeditor.pen`.

## Build and run

The window's front end is built first, then the exe, which carries it:

```powershell
pnpm --dir crates/vi-desktop/ui install
```

```powershell
pnpm --dir crates/vi-desktop/ui build
```

```powershell
cargo build -p vi-desktop --release
```

The app is `target\release\vi-desktop.exe`. It needs the WebView2 runtime, which Windows 11 has.

`cargo xtask dist` does all three, and packs the app with the scripthook for players.

Without the front end built, the crate still compiles, so that `tools/check.ps1` needs no Node: `build.rs` puts a
page in its place that says the front end is missing. An exe built that way shows that page and nothing else.

To work on the front end with reloading, run `pnpm --dir crates/vi-desktop/ui dev` and open
`http://localhost:5173` in a browser. Outside the app the page uses stand-in data (`ui/src/dev/fixture.ts`) and says
so in the status bar; `?game=off` shows it without the game, `?run=threw` makes Run throw, and `?resources` opens
the Resources tab (`?resources=racing` with that script picked).

## What it does

- **Files** at the left are two folders, shown as a tree:
  - `snippets` (`Larp\mods\snippets`): code run on request, once, with Run;
  - `scripts` (`Larp\mods\scripts`): what the game loads at start and on a reload. A green dot marks a script the
    game has loaded; a hollow one, one it did not load (it does not parse, or threw at once); `off`, one turned
    off. A folder at the top without a `main.js` is marked `no main.js: not run`, and an empty folder `empty`.

  The app learns where both are from the scripthook the first time it sees the game, and remembers them
  (`%APPDATA%\city.vi.scripthook.desktop\settings.json`), so both can be edited without the game from then on.
  Folders show as a tree, at any depth, empty ones too. What can be done with a row is in its menu: a right
  click, or the `…` on the row under the pointer. A script's menu turns it off or on, and reloads it alone; a
  folder's makes a file or a folder in it; every row's renames it (F2), copies its full path, and deletes it
  (Del). A folder with files in it is deleted only once confirmed, and `main.js` is renamed or deleted only after
  a warning that the folder stops being a script (which can be turned off with `Don't warn me about main.js
  again`). The `+` of `snippets` and `scripts` makes a file or folder at the top. A file is saved as it is typed.
  The editor knows every script's files, so what one imports from another (`./track/layout.js`, `script:racing`)
  is completed and checked.

  The tree shows every file, not the `.js` ones alone: a script's documents (`.rml`), style sheets (`.rcss`),
  fonts and whatever else it is made of, each with an icon of its kind; names a dot begins are left out. A new
  file's name gets `.js` only when it is given no ending. A text file opens in the editor, RML and RCSS read as
  the HTML and CSS they are, with none of the checking a script has. A file that is not text (a font, a picture,
  or text past two megabytes) opens as a card with its kind, its size and a button that shows it in its folder.
  With a file of a script in front, of any kind, Run is `Reload` of that script; a file that is neither a
  script's nor a snippet has nothing to run.
- **Search** (Ctrl+Shift+F) looks for a text in the text files of the snippets and of every folder of scripts, over
  the window: in any case unless `Aa` (Alt+C) is on, inside words unless `ab` (Alt+W) is, and as a regular
  expression with `.*` (Alt+R). What is selected in the editor is what it starts with. The matches show file by
  file, each with its line; the arrows move among them and Enter opens the file with the match selected. The first
  500 are told. What is being typed is saved first, as the files are read from the disk.
- **Turning a script off** unloads it at once, if the game runs, and keeps it out of every start and reload until
  it is turned on, which loads it. The list is the file `.turned-off` of the scripts folder, which the scripthook
  reads too (`crates/vi-js/README.md`).
- **With no file open** the editor offers a new snippet (Ctrl+N) or a new script (Ctrl+Shift+N), a folder with an
  empty `main.js`.
- **Run** (Ctrl+Enter) runs the open snippet in the game, or what is selected of it. With a script open, the same
  button and keys are **Reload scripts**: everything typed is saved, and the game loads the folder again. A
  snippet is the body of an async function, or one expression: it may `await` and `return`. It runs apart from
  the loaded scripts, and calls what one exports with `(await import("script:racing")).getLap()`
  (`crates/vi-js/README.md`). It is given ten seconds; one that takes longer
  goes on in the game and its result is written to the log.
- **Stop** shows beside Run while the open snippet has something left in the game: code that has not finished, or
  a timer (`setInterval`, `setTick`, a `wait`). It ends every run of that snippet: their timers go, and nothing of
  them runs again. Such a snippet has a dot in the tree. The game is asked for the runs that last once a second.
- **Result** shows the value as the engine prints it, or the error. An error's place is given in the snippet's own
  lines, the line is marked in the editor, and the line in the result leads to it.
- **Console** is the scripthook's log, asked for four times a second: what scripts print, or everything. The app
  adds a row where a run starts and one where it ends. A line the scripthook wrote before the app saw it has no
  time: the link carries none.
- **Install as script** copies the open snippet into `scripts\` and reloads, so it runs with the game from then on.
  It asks before it replaces a file. A snippet with a `return` at the top is no script: the copy is made, the
  reload does not load it, and the app says so.
- **Reload** (the arrows on the `scripts` folder) stops every script and loads `scripts\` again, as F11 in the
  game does. It saves first, since the game reads what is on disk.
- **The editor** is Monaco. It completes and checks against a declaration file made from the commands' signatures
  (`typings`): every command on `natives` with its parameters, its name and hash, what it does, and how sure the
  name is. A command that takes a raw pointer is declared deprecated, with that as the reason.
- **Resources** (the pulse on the `scripts` folder) opens a tab that says what each script costs the game: the
  milliseconds its turn takes of a frame, on average and in its slowest frame, and the commands it calls, over the
  last second, ten seconds or minute, and the memory its engine holds now. Above the table, what all the scripts
  take together, drawn against the length of a frame, their timers and the memory of all the engines. A script
  picked in the table shows how much of its time goes in the game's commands, which of them cost the most, the
  timers that keep it running, and its memory against what an engine may hold, with how it grew over the stretch;
  one that holds four fifths of that is marked. Code run on request shares one engine, so each of its rows shows
  that engine's memory. The game measures
  only while the tab is open and not paused, and the tree and the status bar show the costs meanwhile. A script the
  engine stopped for running 200 ms without waiting is marked, with buttons to reload it or turn it off. A snippet
  that still has a timer after its run has a row too, under its file's name and the run's number, with a button
  that stops it; its cost shows beside the snippet in the tree.
- **The status bar** says whether the game is there and running scripts, its build, the frame and the scripts
  loaded. Without the game, Run, Install and Reload are off and the rest works.

- **The title bar** is the app's own: the window has no frame of the system's. It shows the open snippet, moves the
  window when dragged, and its three buttons minimize, maximize and close it. Closing writes what was typed last.

The app never starts or closes the game and sends it no input.

## How it is made

- The Rust half (`src/`) is a client of the scripthook's named pipe (`crates/vi-link`). `desk` is everything the
  window asks for, with no window in it, and is what the tests cover, against a stand-in for the scripthook on a
  pipe of the test's own. `app` is the Tauri window and a thin command for each thing the window asks.
- The front end (`ui/`) calls those commands and draws what they return. The game is asked for its state once a
  second and for new log lines four times a second, from the page.
- `resources` keeps what the game tells of the scripts' costs for a minute, and works out what the Resources tab
  shows for the stretch of time asked for: the page asks twice a second while the tab is open, and each asking
  brings only the frames since the last. `ui/src/monitor.ts` draws it.
- The window may call the app's own commands, listen to Tauri's events, set its own title and do what its title
  bar's buttons do (`capabilities/default.json`): no file system, no shell, no network. The page loads nothing from outside the exe
  (`csp` in `tauri.conf.json`); Monaco and the fonts are in it.
- `custom-protocol`, a default feature, is what makes the exe show the front end built into it. Without it Tauri
  loads `devUrl` instead.

- The editor is made only once its font has loaded, and measures it again whenever more of it arrives (a part for
  each script is fetched when first shown). Monaco places the caret by a character's measured width, and a width
  measured before the font is there leaves the caret beside the text.

## Known limits

- The folders cannot be chosen: they are where the scripthook says, and the snippets beside the scripts.
- Stopping a run takes its timers, and what it is waiting for never comes. Code that never waits cannot be
  stopped by hand: the engine stops it alone, after 200 ms.
- Open files are read by the checker as one program: a name declared in one is offered in the others. A script
  is checked like a snippet, so a `return` at the top of one is not marked, though the game will not load it.
- A position in an error is a line. The column the engine gives is not shown: for a snippet that is one
  expression it is off by the wrapping.
- Not checked with the game itself yet, only against a stand-in for the scripthook on its pipe.
