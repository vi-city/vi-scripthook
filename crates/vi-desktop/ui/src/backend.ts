// What the window asks of the app's Rust half. The shapes are those of `crates/vi-desktop/src` (`game.rs`,
// `desk.rs`), which serde writes.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";

export type GameState =
  | { state: "absent" }
  | {
      state: "present";
      version: string;
      build: string | null;
      frame: number | null;
      ticking: boolean;
      scripts: string[];
      scripts_dir: string;
      off_dir: string;
      folders: { dir: string; only: string[] | null }[];
    }
  | { state: "failed"; reason: string };

export type Outcome =
  | "returned"
  | "threw"
  | "rejected"
  | "running"
  | "stopped"
  | "not_ticking"
  | "no_game"
  | "failed";

/** `run`, for one still running, is the number `runResult` asks for what it comes to by. */
export type Run = { outcome: Outcome; run: number | null; text: string; line: number | null; ms: number };

export type Level = "error" | "warn" | "info" | "debug" | "trace";
export type LogLine = { number: number; level: Level; source: string; text: string };
export type Log = { lines: LogLine[]; lost: boolean; last: number };

/**
 * A folder of `.js` files the app edits: what is run on request, the first folder the game loads its scripts from
 * (the person's own), and each folder of scripts after it, by its place in the scripthook's list.
 */
export type Place = "snippets" | "scripts" | `scripts.${number}`;

/** A place and where it is, once that is known; `only` are the scripts the game takes from it, all without. */
export type PlaceInfo = { place: Place; dir: string | null; only: string[] | null };

/** `names` are the files and `folders` every folder, empty ones too, by paths with `/`; `off` the scripts turned off. */
export type Folder = { dir: string | null; names: string[]; folders: string[]; off: string[] };

export type Installed = { installed: "exists" } | { installed: "done"; loaded: boolean; scripts: string[] };

/** Code run on request that is not over: its code has not finished, or a timer of it is still to come. */
export type Lasting = { id: number; name: string | null };

/** What a script is waiting for, by what it asked with. */
export type Timers = { waits: number; timeouts: number; intervals: number; ticks: number };

/** One script's cost over the stretch asked for. `history` is the stretch in equal parts, oldest first. */
export type CostRow = {
  /** What the game knows it by, and what it is asked about by. */
  name: string;
  /** What to show it as: a script's name, or the snippet that code run on request is of. */
  title: string;
  /** For code run on request, the number it is stopped by. */
  run: number | null;
  per_frame_ms: number;
  slowest_ms: number;
  slowest_ago_s: number;
  commands: number;
  timers: Timers;
  /** The bytes its engine holds; for code run on request, the engine all such code shares. */
  memory: number;
  /** How many more bytes than when the stretch began: fewer, when below zero. */
  memory_grew: number;
  history: number[];
  /** How long ago the engine stopped a turn of it at the budget. */
  stopped_ago_s: number | null;
};

export type CostDetail = {
  name: string;
  in_commands_ms: number;
  commands: { name: string; calls: number; ms: number }[];
};

/** What the scripts cost (`resources.rs`). `frames` is none until the game has told of some. */
export type Monitor = {
  frames: number;
  frame_ms: number;
  per_frame_ms: number;
  slowest_ms: number;
  commands: number;
  budget_ms: number;
  /** The bytes every engine holds together, and how many one engine may. */
  memory: number;
  memory_limit: number;
  chart: number[];
  scripts: CostRow[];
  detail: CostDetail | null;
};

/** What a file holds: its text, or how many bytes it is when it is none the editor shows (a font, a picture). */
export type Content = { text: string } | { bytes: number };

/** What a search looks for (`search.rs`): a text letter by letter, or a regular expression when `pattern` says so. */
export type Query = { text: string; case: boolean; word: boolean; pattern: boolean };
/** One match: its line, and where in the line it is as the editor counts, both from one, with the line around it. */
export type Match = { line: number; column: number; length: number; before: string; found: string; after: string };
export type FoundIn = { place: Place; name: string; matches: Match[] };
/** `more` when there are more matches than are told. */
export type Found = { files: FoundIn[]; more: boolean };

export interface Backend {
  gameState(): Promise<GameState>;
  /**
   * What the scripts cost over the last `seconds`, and `detail` in particular. With `ask`, the game is asked for
   * what is new, which keeps it measuring. `null` while the game is not there, or not running scripts.
   */
  monitor(seconds: number, detail: string | null, ask: boolean): Promise<Monitor | null>;
  /** `null` while the game is not there. */
  log(after: number): Promise<Log | null>;
  /** `name` is what the run is called while it lasts, where the costs are shown: the snippet's file. */
  run(source: string, name: string | null, timeoutMs: number): Promise<Run>;
  /** What a run told as `running` came to: `running` still while it is; its `ms` is none. */
  runResult(run: number): Promise<Run>;
  /** Stops code run on request by its number. Whether there was such a run, not over yet. */
  stopRun(run: number): Promise<boolean>;
  /** The code run on request that is not over. None while the game is not there, or not running scripts. */
  runs(): Promise<Lasting[]>;
  reload(): Promise<string[]>;
  /** Every place: the snippets, then the folders of scripts in the scripthook's order. */
  places(): Promise<PlaceInfo[]>;
  folder(place: Place): Promise<Folder>;
  /** The file's text. It rejects for a file that is not text. */
  read(place: Place, name: string): Promise<string>;
  content(place: Place, name: string): Promise<Content>;
  /** Shows the file in its folder, in Windows' own file manager. */
  reveal(place: Place, name: string): Promise<void>;
  write(place: Place, name: string, content: string): Promise<void>;
  /** Every match in the text files of every place. It rejects for a pattern that is none. */
  search(query: Query): Promise<Found>;
  create(place: Place, name: string): Promise<void>;
  rename(place: Place, from: string, to: string): Promise<void>;
  remove(place: Place, name: string): Promise<void>;
  createFolder(place: Place, folder: string): Promise<void>;
  renameFolder(place: Place, from: string, to: string): Promise<void>;
  /** How many files went with it. */
  deleteFolder(place: Place, folder: string): Promise<number>;
  /** Turns a script off or on, now and from now on. The scripts loaded after it; `null` without the game. */
  turn(script: string, on: boolean): Promise<string[] | null>;
  /** Loads one script again; the others go on. The scripts loaded after it. */
  reloadScript(script: string): Promise<string[]>;
  /** Copies a snippet into the scripts and reloads. */
  install(name: string, replace: boolean): Promise<Installed>;
  declarations(): Promise<string>;
  setTitle(title: string): Promise<void>;
  /** The window itself, which the app's own title bar moves and sizes. */
  minimize(): Promise<void>;
  toggleMaximize(): Promise<void>;
  isMaximized(): Promise<boolean>;
  close(): Promise<void>;
  /** Calls `changed` whenever the window's size does. */
  onResized(changed: () => void): void;
  /** Calls `changed` whenever files of a folder change on disk, by the app or anything else (`watch.rs`). */
  onFilesChanged(changed: (change: FilesChanged) => void): void;
}

/** Paths in `place`, with `/`, of the files and folders a burst of changes touched. */
export type FilesChanged = { place: Place; names: string[] };

const tauri: Backend = {
  gameState: () => invoke("game_state"),
  monitor: (seconds, detail, ask) => invoke("monitor", { seconds, detail, ask }),
  log: (after) => invoke("log", { after }),
  run: (source, name, timeoutMs) => invoke("run", { source, name, timeoutMs }),
  runResult: (run) => invoke("run_result", { run }),
  stopRun: (run) => invoke("run_stop", { run }),
  runs: () => invoke("runs"),
  reload: () => invoke("reload"),
  places: () => invoke("places"),
  folder: (place) => invoke("folder", { place }),
  read: (place, name) =>
    invoke<Content>("file_read", { place, name }).then((content) =>
      "text" in content ? content.text : Promise.reject(new Error(`${name} is not a text file`)),
    ),
  content: (place, name) => invoke("file_read", { place, name }),
  reveal: (place, name) => invoke("file_reveal", { place, name }),
  write: (place, name, content) => invoke("file_write", { place, name, content }),
  search: (query) => invoke("search", { query }),
  create: (place, name) => invoke("file_create", { place, name }),
  rename: (place, from, to) => invoke("file_rename", { place, from, to }),
  remove: (place, name) => invoke("file_delete", { place, name }),
  createFolder: (place, folder) => invoke("folder_create", { place, folder }),
  renameFolder: (place, from, to) => invoke("folder_rename", { place, from, to }),
  deleteFolder: (place, folder) => invoke("folder_delete", { place, folder }),
  turn: (name, on) => invoke("script_turn", { name, on }),
  reloadScript: (name) => invoke("script_reload", { name }),
  install: (name, replace) => invoke("install", { name, replace }),
  declarations: () => invoke("declarations"),
  setTitle: (title) => getCurrentWindow().setTitle(title),
  minimize: () => getCurrentWindow().minimize(),
  toggleMaximize: () => getCurrentWindow().toggleMaximize(),
  isMaximized: () => getCurrentWindow().isMaximized(),
  close: () => getCurrentWindow().close(),
  onResized: (changed) => void getCurrentWindow().onResized(changed),
  onFilesChanged: (changed) => void listen<FilesChanged>("files-changed", (event) => changed(event.payload)),
};

export const inTheApp = "__TAURI_INTERNALS__" in window;

/** The app's Rust half, or in Vite's dev server outside the app, a stand-in that says it is one. */
export async function backend(): Promise<Backend> {
  if (inTheApp) return tauri;
  if (import.meta.env.DEV) return (await import("./dev/fixture")).fixture;
  throw new Error("This page is the window of vi-desktop: it does nothing outside the app.");
}
