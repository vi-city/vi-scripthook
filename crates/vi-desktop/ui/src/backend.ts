// What the window asks of the app's Rust half. The shapes are those of `crates/vi-desktop/src` (`game.rs`,
// `desk.rs`), which serde writes.

import { invoke } from "@tauri-apps/api/core";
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

export type Run = { outcome: Outcome; text: string; line: number | null; ms: number };

export type Level = "error" | "warn" | "info" | "debug" | "trace";
export type LogLine = { number: number; level: Level; source: string; text: string };
export type Log = { lines: LogLine[]; lost: boolean; last: number };

/** One of the two folders of `.js` files: what is run on request, and what the game loads. */
export type Place = "snippets" | "scripts";

/** `names` are the files and `folders` every folder, empty ones too, by paths with `/`; `off` the scripts turned off. */
export type Folder = { dir: string | null; names: string[]; folders: string[]; off: string[] };

export type Installed = { installed: "exists" } | { installed: "done"; loaded: boolean; scripts: string[] };

export interface Backend {
  gameState(): Promise<GameState>;
  /** `null` while the game is not there. */
  log(after: number): Promise<Log | null>;
  run(source: string, timeoutMs: number): Promise<Run>;
  reload(): Promise<string[]>;
  folder(place: Place): Promise<Folder>;
  read(place: Place, name: string): Promise<string>;
  write(place: Place, name: string, content: string): Promise<void>;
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
}

const tauri: Backend = {
  gameState: () => invoke("game_state"),
  log: (after) => invoke("log", { after }),
  run: (source, timeoutMs) => invoke("run", { source, timeoutMs }),
  reload: () => invoke("reload"),
  folder: (place) => invoke("folder", { place }),
  read: (place, name) => invoke("file_read", { place, name }),
  write: (place, name, content) => invoke("file_write", { place, name, content }),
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
};

export const inTheApp = "__TAURI_INTERNALS__" in window;

/** The app's Rust half, or in Vite's dev server outside the app, a stand-in that says it is one. */
export async function backend(): Promise<Backend> {
  if (inTheApp) return tauri;
  if (import.meta.env.DEV) return (await import("./dev/fixture")).fixture;
  throw new Error("This page is the window of vi-desktop: it does nothing outside the app.");
}
