vi-scripthook {version}
======================

A script hook for GTA VI as larp runs it: JavaScript scripts that call the game's native commands, a desktop app
to write and run them, and an MCP server for AI agents. Story mode only.

INSTALL

1. Close the game.
2. Copy the Larp folder of this package over your larp folder (the one with bin\larp.exe in it). It adds three
   files and changes none of larp's:
     Larp\bin\{proxy}.dll          loads the scripthook when larp starts
     Larp\mods\vi_scripthook.dll   the scripthook
     Larp\mods\vi-mcp.exe          the MCP server, which the scripthook starts with the game
   If Larp\bin\{proxy}.dll is there already, it is another mod's: do not overwrite it.
3. Start the game as usual. The scripthook writes what it does to Larp\mods\vi_scripthook.log.

To remove it, delete those three files.

SETTINGS

The first time the game starts with it, the scripthook writes Larp\mods\vi_scripthook_conf.toml: the folders
the scripts are taken from, the key that reloads them (F11), how long a script may run in a frame, the log file and
how much it says, and whether the MCP server starts and on which port. Each setting says what it does. The
folders of scripts are read again at every reload, so one added there needs no restart of the game; the rest is
read when the game starts. Delete the file to have the defaults written again. This package carries none, so an
update keeps yours.

SCRIPTS

Scripts are .js files in Larp\mods\scripts (make the folder), or folders there with a main.js that imports the
other files of its folder. Each runs apart from the others, and calls what another exports with
import { f } from "script:<name>". The game loads them when it starts, and again when F11 is pressed in its
window. The examples folder of this package has two to start from:
  position.js   logs where the player is, once a second
  selftest.js   checks the scripthook against the game and logs what passed

To write scripts in another editor (VS Code, for one), copy vi-scripthook.d.ts into Larp\mods\scripts: it tells
the editor every command of natives and what else a script sees, so that it completes and checks them.

DESKTOP APP

vi-desktop.exe writes and runs code in the running game: snippets you run once with Ctrl+Enter, and the scripts
of Larp\mods\scripts. It completes the game's commands as you type. It needs the WebView2 runtime, which Windows 11
has. Start it any time; it finds the game by itself once the game runs. The scripthook and the app must come from
one release: the app says so if they do not.

MCP SERVER

While the game runs, an MCP client (Claude Code, for one) can look up commands and run code in the game at
http://127.0.0.1:46829/mcp. Only programs on this machine can reach it.

The code you run is code in your game: a command called with the wrong values can crash it.

LICENSE

MIT: LICENSE.txt in this package. https://github.com/vi-city/vi-scripthook has the source.

The scripts' documents are laid out and drawn by RmlUi (MIT, https://github.com/mikke89/RmlUi), with text by
FreeType: portions of this software are copyright (c) The FreeType Project (www.freetype.org). All rights reserved.
