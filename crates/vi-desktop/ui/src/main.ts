import "@fontsource/ibm-plex-sans/400.css";
import "@fontsource/ibm-plex-sans/500.css";
import "@fontsource/ibm-plex-sans/600.css";
import "@fontsource/jetbrains-mono/400.css";
import "@fontsource/jetbrains-mono/400-italic.css";
import "@fontsource/jetbrains-mono/500.css";
import "./style.css";

import {
  type Backend,
  type GameState,
  type Lasting,
  type Monitor,
  type Place,
  type PlaceInfo,
  backend,
  inTheApp,
} from "./backend";
import { fill, h, icon, must } from "./dom";
import { type Editor, type Position, createEditor, editorReady } from "./editor";
import { type MonitorView, type Stretch, createMonitor } from "./monitor";
import { createConsole } from "./output";
import { ask } from "./dialog";
import { createDisk } from "./disk";
import { createFollow } from "./follow";
import { glyphOf, isCode, labelOf, sized } from "./kinds";
import { type Folders, isScripts, leftOut, scriptsOf, titleOf } from "./places";
import { type Moved, followImports, relative } from "./imports";
import { resizable } from "./resize";
import { createSearch } from "./search";
import { type FileRef, createSidebar } from "./sidebar";
import { createGameActions } from "./titlebar";

const RUN_TIMEOUT_MS = 10_000;
/** How often a run that went on past its time is asked what it came to. */
const RESULT_EVERY_MS = 500;
const SAVE_AFTER_MS = 400;
const STATE_EVERY_MS = 1000;
const LOG_EVERY_MS = 250;
const COSTS_EVERY_MS = 500;
const PIPE = "\\\\.\\pipe\\vi-scripthook";

/** What the editor and the pending saves know a file by: its path from `mods`. */
const key = (file: FileRef) => `${file.place}/${file.name}`;
const fileName = (file: FileRef) => file.name.slice(file.name.lastIndexOf("/") + 1);
/** The folders `file` is in, the nearest first, ending with its place. */
const foldersUp = (file: FileRef) => [file.place, ...file.name.split("/").slice(0, -1)].reverse();
/**
 * What tells a tab apart from the others open with the same file name: the nearest folder of its that is not theirs
 * at the same distance, `racing` for `scripts/racing/main.js` beside `scripts/hud/main.js`. `null` for a name no other
 * open file has.
 */
const hint = (file: FileRef, open: FileRef[]): string | null => {
  const others = open.filter((other) => !same(other, file) && fileName(other) === fileName(file)).map(foldersUp);
  if (others.length === 0) return null;
  const up = foldersUp(file);
  const apart = up.find((folder, at) => others.every((theirs) => theirs[at] !== folder));
  return apart ?? up.slice().reverse().join("\\");
};
/** Whether `file` is in the folder `folder` of its place, at any depth. */
const within = (file: FileRef, place: Place, folder: string) => file.place === place && file.name.startsWith(`${folder}/`);
/** The name a script of one file is imported by: `position` for `position.js`. */
const scriptName = (file: string) => file.replace(/\.js$/, "");
const same = (one: FileRef | null, other: FileRef | null) =>
  one !== null && other !== null && one.place === other.place && one.name === other.name;

async function start(): Promise<void> {
  const app: Backend = await backend();
  resizable(must<HTMLElement>("#app"), must<HTMLElement>("#sidebar"));
  const tabs = must<HTMLElement>("#tabs");
  // A click of the wheel closes a tab, as its × does; pressed, it does not start the browser's scrolling.
  tabs.addEventListener("mousedown", (event) => {
    if (event.button === 1) event.preventDefault();
  });
  tabs.addEventListener("auxclick", (event) => {
    if (event.button !== 1) return;
    (event.target as HTMLElement).closest(".tab")?.querySelector<HTMLButtonElement>(".close")?.click();
  });
  // A wheel turned over the tabs scrolls them sideways, as there is nothing to scroll the other way.
  tabs.addEventListener(
    "wheel",
    (event) => {
      if (event.deltaX !== 0 || event.deltaY === 0) return;
      tabs.scrollLeft += event.deltaY;
      event.preventDefault();
    },
    { passive: false },
  );
  const actions = must<HTMLElement>("#actions");
  const noticeBar = must<HTMLElement>("#notice");
  const editorEmpty = must<HTMLElement>("#editor-empty");
  const fileOther = must<HTMLElement>("#file-other");
  const monitorHost = must<HTMLElement>("#monitor");
  const statusBar = must<HTMLElement>("#status-bar");
  const titleBar = must<HTMLElement>("#title-bar");
  const gameActions = createGameActions({
    follow: (on) => {
      follow.set(on);
      render();
    },
    monitor: () => showMonitor(),
    reload: () => void reload(),
  });

  let game: GameState = { state: "absent" };
  const folders: Folders = { snippets: null, scripts: null };
  /** Every place, in the tree's order: the snippets, then the folders of scripts as the scripthook lists them. */
  let places: PlaceInfo[] = [
    { place: "snippets", dir: null, only: null },
    { place: "scripts", dir: null, only: null },
  ];
  /** The folders of scripts the game last told, to read the places again when its settings change them. */
  let toldFolders = "";
  const scriptPlaces = () => places.filter((info) => isScripts(info.place));
  let open: FileRef[] = [];
  /** The open files that are not text, by their keys: how many bytes each is. The editor holds nothing of them. */
  const others = new Map<string, number>();
  /** What the editor is to show for a file in front: its key, or nothing for one that is not text. */
  const inEditor = (file: FileRef | null) => (file !== null && !others.has(key(file)) ? key(file) : null);
  let active: FileRef | null = null;
  let position: Position = { line: 1, column: 1 };
  let running = false;
  let reloading = false;
  /** The Resources tab: whether it is open, and whether it is the one in front. */
  let monitorOpen = false;
  let monitorFront = false;
  let monitorPaused = false;
  let costs: Monitor | null = null;
  let stretch: Stretch = 10;
  let costsOf: string | null = null;
  let askingCosts = false;
  /** The code run on request that is not over, as the game last told. */
  let lasting: Lasting[] = [];
  const saves = new Map<string, { file: FileRef; timer: number; text: string }>();

  await editorReady();
  const console_ = createConsole((line) => editor.revealLine(line));
  const editor: Editor = createEditor(must<HTMLElement>("#editor"), await app.declarations(), {
    changed: (fileKey, text) => {
      const file = open.find((candidate) => key(candidate) === fileKey);
      if (!file) return;
      // Typed by the person, not put in from the disk.
      if (editor.focused()) {
        follow.typed();
        follow.kept(file);
      }
      if (disk.toSave(fileKey, text)) saveSoon(file, text);
      else forgetSave(file);
    },
    navigate: (fileKey, at) => {
      // A key is the place, then the file's path in it.
      const slash = fileKey.indexOf("/");
      const place = places.find((info) => info.place === fileKey.slice(0, slash))?.place;
      if (place === undefined) return;
      void openFile({ place, name: fileKey.slice(slash + 1) }).then(() => editor.reveal(at));
    },
    moved: (next) => {
      position = next;
      renderStatus();
    },
    run: () => void primaryAction(),
    importable: (fileKey) => importable(fileKey),
  });
  const disk = createDisk({
    open: () => open,
    reloadFolders: loadFolders,
    listed: (file) => folders[file.place]?.names.includes(file.name) ?? false,
    read: (file) => app.read(file.place, file.name).catch(() => null),
    write: (file, text) => app.write(file.place, file.name, text).catch(failed(`${file.name} was not saved`)),
    inEditor: (fileKey) => editor.text(fileKey),
    replace: (fileKey, text) => editor.replace(fileKey, text),
    forgetSave,
    close: closeTab,
    changed: () => render(),
    changedOutside: (file, before, after) => {
      // A script the checker knows, not open: what it imports from is checked against what it is now.
      if (before === null && editor.knows(key(file))) editor.replace(key(file), after);
      void follow.changed(file, before, after).then(render);
    },
  });
  const follow = createFollow(must<HTMLElement>("#editor-area"), {
    isOpen: (file) => open.some((candidate) => same(candidate, file)),
    isActive: (file) => same(active, file) && !monitorFront,
    open: (file, text, front) => openFromDisk(file, text, front),
    close: closeTab,
    clean: (file) => !saves.has(key(file)) && disk.stateOf(key(file)) === null,
    flash: (fileKey, from, to) => editor.flash(fileKey, from, to),
  });
  const sidebar = createSidebar(must<HTMLElement>("#files"), {
    open: (file) => void openFile(file),
    createFile: (file) =>
      disk.ownWork(file.place, async () => {
        await app.create(file.place, file.name);
        await loadFolders();
        await openFile(file);
      }),
    createFolder: (place, folder) =>
      disk.ownWork(place, async () => {
        await app.createFolder(place, folder);
        await loadFolders();
      }),
    createScript: (name) =>
      disk.ownWork("scripts", async () => {
        const main: FileRef = { place: "scripts", name: `${name}/main.js` };
        await app.create(main.place, main.name);
        await loadFolders();
        await openFile(main);
      }),
    rename: (file, to) => disk.ownWork(file.place, () => rename(file, to)),
    renameFolder: (place, from, to) => disk.ownWork(place, () => renameFolder(place, from, to)),
    remove: (file) => disk.ownWork(file.place, () => remove(file)),
    removeFolder: (place, folder) => disk.ownWork(place, () => removeFolder(place, folder)),
    turn: (script, on) => turn(script, on),
    reloadScript: (script) => reloadOne(script),
    copyPath: (place, path) => {
      const dir = folders[place]?.dir;
      if (dir) void navigator.clipboard.writeText(`${dir}\\${path.replace(/\//g, "\\")}`);
    },
  });

  async function rename(file: FileRef, to: string): Promise<void> {
    const before = await beforeMoving(file.place);
    await app.rename(file.place, file.name, to);
    const went: Moved = (name) => (name === file.name ? to : null);
    moved(file.place, went);
    const atTop = !file.name.includes("/") && !to.includes("/");
    const scripts = atTop && isCode(file.name) && isCode(to) ? [file.name, to].map(scriptName) : null;
    await afterMoving(file.place, before, went, scripts);
  }

  async function renameFolder(place: Place, from: string, to: string): Promise<void> {
    const before = await beforeMoving(place);
    await app.renameFolder(place, from, to);
    const went: Moved = (name) => (name.startsWith(`${from}/`) ? to + name.slice(from.length) : null);
    moved(place, went);
    await afterMoving(place, before, went, !from.includes("/") && !to.includes("/") ? [from, to] : null);
  }

  async function remove(file: FileRef): Promise<void> {
    forgetSave(file);
    await app.remove(file.place, file.name);
    closeTab(file);
    await loadFolders();
  }

  async function removeFolder(place: Place, folder: string): Promise<void> {
    const files = (folders[place]?.names ?? []).filter((name) => name.startsWith(`${folder}/`));
    if (files.length > 0) {
      const answer = await ask({
        title: `Delete ${folder}?`,
        body: `${folder} and the ${files.length} file${files.length === 1 ? "" : "s"} in it go for good.`,
        confirm: "Delete it",
        keep: "Keep it",
        danger: true,
      });
      if (!answer.confirmed) return;
    }
    for (const file of open.filter((candidate) => within(candidate, place, folder))) {
      forgetSave(file);
      closeTab(file);
    }
    await app.deleteFolder(place, folder);
    await loadFolders();
  }

  const search = createSearch(must<HTMLElement>("#search"), {
    // What is still being typed is searched too: the files are read from the disk.
    search: (query) => saveAll().then(() => app.search(query)),
    open: (file, at) => {
      const range = {
        startLineNumber: at.line,
        startColumn: at.column,
        endLineNumber: at.line,
        endColumn: at.column + at.length,
      };
      void openFile(file).then(() => editor.reveal(range));
    },
    placed: (place) => {
      const info = places.find((candidate) => candidate.place === place);
      return info ? titleOf(info) : place;
    },
  });

  const monitor = createMonitor(monitorHost, {
    select: (name) => {
      costsOf = name;
      renderMonitor();
      void pollCosts();
    },
    setStretch: (seconds) => {
      stretch = seconds;
      renderMonitor();
      void pollCosts();
    },
    setPaused: (paused) => {
      monitorPaused = paused;
      render();
      void pollCosts();
    },
    reloadScript: (name) => void reloadOne(name).catch(failed(`${name} was not reloaded`)),
    turnOff: (name) => void turn(name, false).catch(failed(`${name} was not turned off`)),
    stopRun: (run, title) => void stopRun(run, title).catch(failed(`${title} was not stopped`)),
  });

  /** Stops what the snippet `name` left running in the game: every run of it that is not over. */
  async function stopSnippet(name: string): Promise<void> {
    for (const run of lasting.filter((candidate) => candidate.name === name)) await app.stopRun(run.id);
    await caughtUp();
    console_.mark("ok", `stopped ${name}`);
    await pollState();
  }

  async function stopRun(run: number, title: string): Promise<void> {
    const stopped = await app.stopRun(run);
    await caughtUp();
    console_.mark(stopped ? "ok" : "wait", stopped ? `stopped ${title}` : `${title} was over already`);
    if (costsOf !== null && costs?.scripts.find((row) => row.name === costsOf)?.run === run) costsOf = null;
    await pollCosts();
  }

  async function turn(script: string, on: boolean): Promise<void> {
    await saveAll();
    const loaded = await app.turn(script, on);
    await caughtUp();
    console_.mark(on ? "ok" : "wait", `${script} turned ${on ? "on" : "off"}${loaded ? "" : ": the game is not running"}`);
    await loadFolders();
    await pollState();
  }

  /** What the file `fileKey` may import: the files of its own script by a path from it, then the other scripts. */
  function importable(fileKey: string): string[] {
    const slash = fileKey.indexOf("/");
    const place = places.find((info) => info.place === fileKey.slice(0, slash))?.place;
    const name = fileKey.slice(slash + 1);
    const scripts = scriptPlaces()
      .flatMap((info) => scriptsOf(folders[info.place] ?? null))
      .map((script) => script.replace(/\.js$/, ""));
    const ofScripts = place !== undefined && isScripts(place);
    // A script's own name, which it does not import: its folder, or its file without `.js`.
    const own = ofScripts ? name.split("/")[0]?.replace(/\.js$/, "") : null;
    const files: string[] = [];
    if (ofScripts && name.includes("/")) {
      const from = name.split("/").slice(0, -1);
      for (const file of folders[place]?.names ?? []) {
        if (file === name || !isCode(file) || !file.startsWith(`${from[0]}/`)) continue;
        files.push(relative(from, file.split("/")));
      }
    }
    files.sort((a, b) => a.split("/").length - b.split("/").length || a.localeCompare(b));
    const others = [...new Set(scripts)].filter((script) => script !== own).sort();
    return [...files, ...others.map((script) => `script:${script}`)];
  }

  /** Gives the open files of `place` the names `rename` gives them, as their file or folder was renamed. */
  function moved(place: Place, rename: (name: string) => string | null): void {
    open = open.map((file) => {
      const to = file.place === place ? rename(file.name) : null;
      if (to === null) return file;
      const renamed: FileRef = { place, name: to };
      editor.rename(key(file), key(renamed));
      disk.rename(key(file), key(renamed));
      const bytes = others.get(key(file));
      if (bytes !== undefined) {
        others.delete(key(file));
        others.set(key(renamed), bytes);
      }
      if (same(active, file)) active = renamed;
      return renamed;
    });
  }

  /** Saves what is still being typed, as the imports are read from the files. The paths `place` has before a move. */
  async function beforeMoving(place: Place): Promise<Set<string>> {
    await Promise.all([...saves.values()].map((pending) => saveNow(pending.file)));
    return new Set(folders[place]?.names ?? []);
  }

  /**
   * Points the imports of every file of `place` where the files that `went` are now, and, for a script at the top of
   * the scripts renamed from `scripts[0]` to `scripts[1]`, the `script:` imports of the scripts and snippets at its
   * new name, in whichever folder they are. Then reads the folders again.
   */
  async function afterMoving(place: Place, before: Set<string>, went: Moved, scripts: string[] | null): Promise<void> {
    const [from, to] = isScripts(place) && scripts !== null ? scripts : [];
    const renamed = new Map(from !== undefined && to !== undefined && from !== to ? [[from, to]] : []);
    const updated: string[] = [];
    const follow = async (inPlace: Place, names: Iterable<string>, moves: Moved) => {
      for (const was of names) {
        // Only a script's own code imports.
        if (!isCode(was)) continue;
        const now = moves(was) ?? was;
        const text = await app.read(inPlace, now).catch(() => null);
        if (text === null) continue;
        const next = followImports(text, was, now, before, moves, renamed, isScripts(inPlace));
        for (const file of next.cannot) {
          console_.mark("bad", `${now} imports ${file}, a file of another script now: import it by script: instead`);
        }
        if (next.text === text) continue;
        await app.write(inPlace, now, next.text);
        disk.wrote(key({ place: inPlace, name: now }), next.text);
        editor.replace(key({ place: inPlace, name: now }), next.text);
        updated.push(now);
      }
    };
    try {
      await follow(place, before, went);
      const others = renamed.size > 0 ? places.filter((info) => info.place !== place) : [];
      for (const other of others) await follow(other.place, folders[other.place]?.names ?? [], () => null);
    } catch (reason) {
      failed("Not every import was updated")(reason);
    }
    if (updated.length > 0) console_.mark("ok", `imports updated in ${updated.join(", ")}`);
    await loadFolders();
  }

  function notice(message: string | null, problem = false, ...buttons: HTMLElement[]): void {
    noticeBar.hidden = message === null;
    noticeBar.className = problem ? "problem" : "";
    if (message === null) return;
    const dismiss = h("button", { class: "icon-button", title: "Dismiss", onclick: () => notice(null) }, icon("x", 13));
    fill(noticeBar, h("span", { class: "message" }, message), ...buttons, dismiss);
  }
  const failed = (what: string) => (reason: unknown) => notice(`${what}: ${String(reason)}`, true);

  // Saving

  function saveSoon(file: FileRef, text: string): void {
    window.clearTimeout(saves.get(key(file))?.timer);
    saves.set(key(file), { file, text, timer: window.setTimeout(() => void saveNow(file), SAVE_AFTER_MS) });
  }
  async function saveNow(file: FileRef): Promise<void> {
    const pending = saves.get(key(file));
    if (!pending) return;
    forgetSave(file);
    // Known before it is written: the watch may tell of the write before the write's own answer comes.
    disk.wrote(key(file), pending.text);
    await app.write(file.place, file.name, pending.text).catch(failed(`${file.name} was not saved`));
  }
  function forgetSave(file: FileRef): void {
    window.clearTimeout(saves.get(key(file))?.timer);
    saves.delete(key(file));
  }
  const saveAll = () => Promise.all([...saves.values()].map((pending) => saveNow(pending.file)));

  // Files and tabs

  async function loadFolders(): Promise<void> {
    places = await app.places().catch((reason) => {
      failed("The folders could not be listed")(reason);
      return places;
    });
    for (const { place } of places) {
      folders[place] = await app.folder(place).catch((reason) => {
        failed(`The ${place} folder could not be read`)(reason);
        return folders[place] ?? null;
      });
    }
    // A folder the scripthook no longer takes scripts from is no place any more.
    for (const place of Object.keys(folders) as Place[]) {
      if (!places.some((info) => info.place === place)) delete folders[place];
    }
    editor.setScriptPlaces(scriptPlaces().map((info) => info.place));
    render();
    await knowScripts();
  }

  /** Every script's files, given to the checker, so that what one imports from another is checked and completed. */
  async function knowScripts(): Promise<void> {
    const files = scriptPlaces().flatMap(({ place }) =>
      (folders[place]?.names ?? []).filter(isCode).map((name): FileRef => ({ place, name })),
    );
    editor.keepOnly(new Set([...files.map(key), ...open.map(key)]));
    for (const file of files) {
      // Not read again if open: what is typed there is newer than the file.
      if (open.some((candidate) => same(candidate, file)) || editor.knows(key(file))) continue;
      const text = await app.read(file.place, file.name).catch(() => null);
      if (text !== null) editor.know(key(file), text);
    }
  }
  async function openFile(file: FileRef): Promise<void> {
    follow.kept(file);
    if (!open.some((candidate) => same(candidate, file))) {
      const content = await app.content(file.place, file.name).catch(failed(`${file.name} could not be opened`));
      if (content === undefined) return;
      open.push(file);
      if ("text" in content) {
        disk.seen(key(file), content.text);
        editor.show(key(file), content.text);
      } else {
        others.set(key(file), content.bytes);
        editor.show(null);
      }
    } else editor.show(inEditor(file));
    active = file;
    monitorFront = false;
    render();
  }
  /** Opens a file another program wrote, with what it wrote: in front, or behind the file in front. */
  async function openFromDisk(file: FileRef, text: string, front: boolean): Promise<void> {
    if (!open.some((candidate) => same(candidate, file))) {
      open.push(file);
      disk.seen(key(file), text);
      if (front) editor.show(key(file), text);
      else editor.know(key(file), text);
    } else if (front) editor.show(key(file));
    if (front) {
      active = file;
      monitorFront = false;
    }
    render();
  }

  // The Resources tab

  const monitorView = (): MonitorView => ({
    game: game.state !== "present" ? "absent" : game.frame !== null && game.ticking ? "running" : "waiting",
    data: costs,
    paused: monitorPaused,
    seconds: stretch,
    selected: costsOf,
  });
  function showMonitor(): void {
    monitorOpen = true;
    monitorFront = true;
    render();
    void pollCosts();
  }
  function closeMonitor(): void {
    monitorOpen = false;
    monitorFront = false;
    monitorPaused = false;
    costs = null;
    render();
  }
  /** Asks the game what is new, which keeps it measuring; while paused, only works out again what is known. */
  async function pollCosts(): Promise<void> {
    if (!monitorOpen || askingCosts) return;
    const measuring = game.state === "present" && game.ticking;
    if (!measuring && !monitorPaused) return;
    askingCosts = true;
    // A link that fails shows in the status bar; the numbers there are stay meanwhile.
    const next = await app.monitor(stretch, costsOf, !monitorPaused).catch(() => null);
    askingCosts = false;
    if (next !== null) costs = next;
    renderMonitor();
    renderStatus();
  }
  function renderMonitor(): void {
    monitorHost.hidden = !monitorFront;
    if (monitorFront) {
      monitor.render(monitorView());
      fill(actions, ...monitor.actions(monitorView()));
    }
    const measured = monitorOpen && !monitorPaused && game.state === "present" && game.ticking ? costs : null;
    // A script by its name; a snippet by its file, for all of its runs that last.
    const shown = measured && new Map<string, number>();
    for (const row of measured?.scripts ?? []) {
      const place = row.run === null ? row.name : `snippet:${row.title}`;
      shown?.set(place, (shown.get(place) ?? 0) + row.per_frame_ms);
    }
    sidebar.showCosts(shown);
  }
  function closeTab(file: FileRef): void {
    void saveNow(file);
    const at = open.findIndex((candidate) => same(candidate, file));
    if (at < 0) return;
    open.splice(at, 1);
    const text = editor.text(key(file));
    editor.close(key(file));
    others.delete(key(file));
    // A script's file is still there for the others to import: the checker keeps it, as it was in the tab.
    const stays = isScripts(file.place) && isCode(file.name) && (folders[file.place]?.names.includes(file.name) ?? false);
    if (stays && text !== null) editor.know(key(file), text);
    disk.forget(key(file));
    if (same(active, file)) {
      active = open[Math.min(at, open.length - 1)] ?? null;
      editor.show(inEditor(active));
    }
    render();
  }

  // The game

  /** Ctrl+Enter and the button beside the tabs: a snippet is run, a script is loaded by a reload. */
  /** The script the file open belongs to: its folder at the top of the scripts, or the file itself there. */
  function scriptOfActive(): string | null {
    if (active === null || !isScripts(active.place)) return null;
    // A file at the top that is no code is no script, and belongs to none: a read-me beside the scripts.
    return active.name.includes("/") || isCode(active.name) ? (active.name.split("/")[0] ?? null) : null;
  }
  /** Whether the file open is code run on request: a snippet. */
  const snippetIsActive = () => active !== null && active.place === "snippets" && isCode(active.name);

  /** Ctrl+Enter and the button beside the tabs: a snippet is run, a script is loaded again, it alone. */
  async function primaryAction(): Promise<void> {
    if (monitorFront) return;
    const script = scriptOfActive();
    if (script !== null) {
      if (!reloading) await reloadOne(script).catch(failed(`${script} was not reloaded`));
    } else if (snippetIsActive()) await run();
  }

  /** Saves what is typed, and loads the script `script` again from its files; the others go on. */
  async function reloadOne(script: string): Promise<void> {
    reloading = true;
    render();
    try {
      await saveAll();
      const loaded = await app.reloadScript(script);
      const ok = loaded.includes(script);
      await caughtUp();
      console_.mark(ok ? "ok" : "bad", ok ? `reloaded ${script}` : `${script} did not load: the lines above say why`);
      if (ok) notice(null);
      else notice(`${script} did not load: the console says why.`, true);
    } finally {
      reloading = false;
      await pollState();
    }
  }

  async function run(): Promise<void> {
    const code = editor.code();
    if (!code || active === null || running) return;
    const ranFile = active;
    const name = ranFile.name;
    running = true;
    editor.markError(null);
    console_.mark("run", code.firstLine === 1 ? name : `${name}, from line ${code.firstLine}`);
    render();
    const started = Date.now();
    const ran = await app.run(code.source, name, RUN_TIMEOUT_MS).catch((reason) => ({
      outcome: "failed" as const,
      run: null,
      text: String(reason),
      line: null,
      ms: 0,
    }));
    running = false;
    if (ran.line !== null && same(active, ranFile)) editor.markError(code.firstLine + ran.line - 1);
    await caughtUp();
    console_.result(name, ran, code.firstLine);
    render();
    // Whether it left something running shows at once, not at the next look at the game.
    await pollState();
    if (ran.outcome === "running" && ran.run !== null) void awaitResult(ranFile, ran.run, code.firstLine, started);
  }

  /** What a run that went on past its time comes to, shown in the console as any run's result once it comes. */
  async function awaitResult(file: FileRef, run: number, firstLine: number, started: number): Promise<void> {
    for (;;) {
      await new Promise((done) => setTimeout(done, RESULT_EVERY_MS));
      const now = await app.runResult(run).catch(() => null);
      // The game was closed, or its scripthook keeps no results: the console said already that it went on there.
      if (now === null || now.outcome === "failed" || now.outcome === "no_game") return;
      // Still going, or the game is paused.
      if (now.outcome === "running" || now.outcome === "not_ticking") continue;
      if (now.line !== null && same(active, file)) editor.markError(firstLine + now.line - 1);
      await caughtUp();
      console_.result(file.name, { ...now, ms: Date.now() - started }, firstLine);
      await pollState();
      return;
    }
  }

  async function reload(): Promise<void> {
    if (reloading) return;
    reloading = true;
    render();
    // The game loads what is on disk.
    await saveAll();
    // The script of the file open: its folder at the top of the scripts, or the file itself there.
    const edited = scriptOfActive();
    await app.reload().then(async (scripts) => {
      await caughtUp();
      console_.mark("ok", scripts.length ? `reloaded: ${scripts.join(", ")}` : "reloaded: no scripts");
      if (edited !== null && !scripts.includes(edited)) {
        notice(`${edited} did not load: the console says why.`, true);
      } else notice(null);
    }, failed("The scripts were not reloaded"));
    reloading = false;
    await pollState();
  }

  async function install(replace: boolean): Promise<void> {
    if (active === null || !snippetIsActive()) return;
    const name = active.name;
    await saveNow(active);
    const installed = await disk
      .ownWork("scripts", () => app.install(name, replace))
      .catch(failed(`${name} was not installed`));
    if (!installed) return;
    if (installed.installed === "exists") {
      const yes = h("button", { class: "text-button", onclick: () => void install(true) }, "Replace it");
      notice(`The scripts folder has a ${name} already.`, false, yes);
      return;
    }
    if (installed.loaded) notice(`${name} is in the scripts folder and loaded. It runs with the game from now on.`);
    else notice(`${name} is in the scripts folder, but it did not load: the console says why.`, true);
    console_.mark(installed.loaded ? "ok" : "bad", `installed ${name}`);
    // The script may be open as a tab of its own, showing what the copy has just replaced.
    const script: FileRef = { place: "scripts", name };
    if (open.some((candidate) => same(candidate, script))) {
      forgetSave(script);
      const text = await app.read("scripts", name).catch(failed(`${name} could not be read again`));
      if (text !== undefined) editor.replace(key(script), text);
    }
    await loadFolders();
    await pollState();
  }

  async function pollState(): Promise<void> {
    const before = game.state;
    game = await app.gameState().catch((reason) => ({ state: "failed" as const, reason: String(reason) }));
    // The folders are found through the game, which reads them from its settings again at every reload.
    const told = game.state === "present" ? JSON.stringify(game.folders) : toldFolders;
    const changed = told !== toldFolders;
    toldFolders = told;
    if (game.state === "present" && (before !== "present" || !folders.scripts?.dir || changed)) await loadFolders();
    console_.setEmpty(
      "No lines yet. What scripts print, and what Ctrl+Enter runs, appears here.",
      game.state !== "present",
    );
    // The frame changes with every look, and only the status bar shows it: the rest is drawn again only when it
    // has something new to show, so that a name being typed in the sidebar is left alone.
    const ticking = game.state === "present" && game.ticking;
    // A link that fails shows in the status bar: the runs last known stay meanwhile.
    lasting = ticking ? await app.runs().catch(() => lasting) : [];
    const shown = JSON.stringify({ ...game, frame: null, lasting });
    if (shown === lastShown) renderStatus();
    else render();
    lastShown = shown;
  }

  let lastShown = "";
  let shownTab: string | null = null;
  let lastTitle: string | null = null;
  let maximized = false;
  let after = 0;
  let seenLog = false;
  let readingLog: Promise<void> | null = null;
  /** Shows the lines the game has written since the last look. One look at a time: a second asker waits for it. */
  function pollLog(): Promise<void> {
    readingLog ??= readLog().finally(() => {
      readingLog = null;
    });
    return readingLog;
  }
  /**
   * Shows every line the game has written by now. The app's own rows about the game (stopped, turned off,
   * reloaded) come after it: a line written before the script stopped would else show below the row that says
   * it stopped, the log being read only four times a second.
   */
  async function caughtUp(): Promise<void> {
    // A look already on its way may have been answered before the last lines were written.
    await readingLog;
    await pollLog();
  }
  async function readLog(): Promise<void> {
    if (game.state !== "present") return;
    const log = await app.log(after).catch(() => null);
    if (!log) return;
    if (log.last < after) {
      // The numbers start over with the game.
      console_.mark("wait", "the game was started again");
      after = 0;
      seenLog = false;
      return;
    }
    // What the game wrote before the app first looked is left out: the console starts from now.
    if (seenLog) {
      if (log.lost) console_.mark("wait", "older lines were dropped before they could be shown");
      console_.append(log.lines);
    }
    after = log.last;
    seenLog = true;
  }

  // Drawing

  function renderTabs(): void {
    fill(
      tabs,
      ...open.map((file) => {
        const close = h(
          "button",
          {
            class: "icon-button close",
            title: "Close",
            onclick: (event) => {
              event.stopPropagation();
              closeTab(file);
            },
          },
          icon("x", 13),
        );
        // A place is known to the person by its folder's name, not by the app's name for it (`scripts.1`).
        const info = places.find((candidate) => candidate.place === file.place);
        const placed = info ? titleOf(info) : file.place;
        const told = hint(file, open);
        const apart = told === file.place ? placed : told;
        return h(
          "div",
          {
            class: `tab${same(file, active) && !monitorFront ? " active" : ""}${follow.isPreview(file) ? " preview" : ""}`,
            title: `${info?.dir ?? placed}\\${file.name.replace(/\//g, "\\")}`,
            onclick: () => void openFile(file),
          },
          icon(glyphOf(file.name)),
          h("span", { class: "name" }, fileName(file)),
          apart !== null && h("span", { class: "where" }, apart),
          disk.stateOf(key(file)) === "changed" && h("span", { class: "disk-changed", title: "Changed on disk" }),
          disk.stateOf(key(file)) === "deleted" && h("span", { class: "disk-deleted" }, "deleted"),
          close,
        );
      }),
    );
    // Only when another tab becomes the active one: tabs the person scrolled away are left where they are.
    if (monitorOpen) {
      const close = h(
        "button",
        {
          class: "icon-button close",
          title: "Close",
          onclick: (event) => {
            event.stopPropagation();
            closeMonitor();
          },
        },
        icon("x", 13),
      );
      const tab = h(
        "div",
        { class: monitorFront ? "tab monitor-tab active" : "tab monitor-tab", title: "What each script costs the game", onclick: showMonitor },
        icon("activity"),
        h("span", {}, "Resources"),
        close,
      );
      tabs.append(tab);
    }
    const activeKey = monitorFront ? "<resources>" : active && key(active);
    if (activeKey !== shownTab) tabs.querySelector(".tab.active")?.scrollIntoView({ block: "nearest", inline: "nearest" });
    shownTab = activeKey;
    const present = game.state === "present";
    const nothing = active === null;
    const script = scriptOfActive();
    const forScript = script !== null;
    const turnedOff = script !== null && (folders.scripts?.off.includes(script) ?? false);
    // A script the game does not take from its folder, or takes from an earlier one, is not loaded from here.
    const out = script !== null && active !== null ? leftOut(places, folders, active.place, script) : null;
    // A file that is neither a script's nor a snippet has nothing to run or load: a read-me, a snippet's document.
    const idle = !forScript && !snippetIsActive();
    const installButton = h(
      "button",
      {
        class: "action",
        title: "Copy this snippet into the scripts folder and reload, so it runs with the game",
        disabled: !present || nothing,
        onclick: () => void install(false),
      },
      icon("install"),
      "Install as script",
    );
    const primary = h(
      "button",
      {
        class: "action primary",
        title:
          out !== null
            ? `The game does not load this ${script}: ${out}`
            : turnedOff
              ? `${script} is turned off: turn it on from its menu`
              : forScript
                ? `Save, and load ${script} again; the other scripts go on`
                : "Run in the game",
        disabled: !present || nothing || idle || running || reloading || turnedOff || out !== null,
        onclick: () => void primaryAction(),
      },
      icon(forScript ? "reload" : "play", 13),
      forScript ? `Reload ${script}` : "Run",
      h("span", { class: "key" }, "Ctrl ↵"),
    );
    const snippet = active?.place === "snippets" ? active.name : null;
    const left = lasting.filter((run) => run.name === snippet).length;
    const stopButton =
      snippet !== null &&
      left > 0 &&
      h(
        "button",
        {
          class: "action",
          title: `${snippet} still has a timer in the game: stop it, so that nothing of it runs again`,
          onclick: () => void stopSnippet(snippet).catch(failed(`${snippet} was not stopped`)),
        },
        icon("stopped", 13),
        left > 1 ? `Stop ${left} runs` : "Stop",
      );
    fill(actions, stopButton, snippetIsActive() && installButton, primary);
    editorEmpty.hidden = !nothing || monitorFront;
    renderOther();
    if (nothing && !editorEmpty.firstChild) fill(editorEmpty, startScreen());
  }

  /** In place of the editor, for a file in front that is not text: what it is, and a way to it on the disk. */
  function renderOther(): void {
    const file = monitorFront ? null : active;
    const bytes = file === null ? undefined : others.get(key(file));
    fileOther.hidden = bytes === undefined;
    if (file === null || bytes === undefined) return;
    const reveal = () => void app.reveal(file.place, file.name).catch(failed(`${file.name} could not be shown`));
    fill(
      fileOther,
      icon(glyphOf(file.name), 28),
      h("div", { class: "title" }, fileName(file)),
      h("div", { class: "facts" }, `${labelOf(file.name)}  ·  ${sized(bytes)}`),
      h("div", { class: "body" }, "Not a text file: the app lists it here, and does not open it."),
      h("button", { class: "action", onclick: reveal }, icon("folderOpen", 13), "Show in folder"),
    );
  }

  function renderStatus(): void {
    const stat = (label: string, value: string) =>
      h("span", { class: "stat" }, label, h("span", { class: "value" }, value));
    const left = h("div", { class: "group" });
    if (game.state === "absent") {
      left.append(h("span", { class: "state absent" }, h("span", { class: "dot" }), "Game not running"));
    } else if (game.state === "failed") {
      left.append(h("span", { class: "state failed", title: game.reason }, h("span", { class: "dot" }), "Link failed"));
    } else {
      const [tone, label] =
        game.frame === null
          ? ["waiting", "Game starting"]
          : game.ticking
            ? ["", "Game running"]
            : ["waiting", "Not running scripts: loading or paused"];
      left.append(
        h("span", { class: `state ${tone}` }, h("span", { class: "dot" }), label),
        stat("build", game.build ?? "unknown"),
        stat("frame", game.frame === null ? "none" : game.frame.toLocaleString("en-US").replace(/,/g, " ")),
        stat("scripts", `${game.scripts.length} loaded${folders.scripts?.off.length ? `, ${folders.scripts.off.length} off` : ""}`),
      );
      if (monitorOpen && !monitorPaused && game.ticking && costs !== null && costs.frames > 0) {
        left.append(stat("scripts take", `${costs.per_frame_ms.toFixed(2)} ms`));
      }
    }
    if (!inTheApp) left.append(h("span", { class: "stat" }, "stand-in data: not the app"));
    const shown = monitorFront ? null : active;
    const bytes = shown === null ? undefined : others.get(key(shown));
    const right = h(
      "div",
      { class: "group right" },
      shown !== null && bytes === undefined && h("span", {}, `Ln ${position.line}, Col ${position.column}`),
      bytes !== undefined && h("span", {}, sized(bytes)),
      h("span", {}, shown === null ? "JavaScript" : labelOf(shown.name)),
      h("span", { class: "mono" }, PIPE),
    );
    fill(statusBar, left, right);
  }

  /** The file in front and how it stands with the disk, as the notice last showed it: shown again only on a change. */
  let diskNoticeOf: string | null = null;
  function renderDiskNotice(): void {
    const front = monitorFront ? null : active;
    const state = front && disk.stateOf(key(front));
    const now = front && state ? `${key(front)} ${state}` : null;
    if (now === diskNoticeOf) return;
    const was = diskNoticeOf;
    diskNoticeOf = now;
    const said = front && disk.notice(front);
    if (said) {
      // With no ×: the file is not saved until one of its buttons is chosen, so it stays until then.
      const glyph = icon(said.state === "deleted" ? "trash" : "warn", 14);
      glyph.classList.add(said.state);
      noticeBar.hidden = false;
      noticeBar.className = "";
      fill(noticeBar, glyph, h("span", { class: "message" }, said.message), ...said.buttons);
    } else if (was !== null) notice(null);
  }

  function render(): void {
    const running = lasting.flatMap((run) => (run.name === null ? [] : [run.name]));
    sidebar.render({ places, folders, active: monitorFront ? null : active, game, running });
    gameActions.update({ following: follow.on(), monitorOpen, canReload: game.state === "present" && !reloading });
    renderTabs();
    renderDiskNotice();
    renderMonitor();
    renderStatus();
    const shown = monitorFront ? "Resources" : active?.name;
    const title = shown === undefined ? "vi-scripthook" : `${shown} — vi-scripthook`;
    if (title !== lastTitle) {
      void app.setTitle(title);
      renderTitle();
    }
    lastTitle = title;
  }

  /** The window's own title bar: Tauri moves the window by what is marked as a drag region. */
  function renderTitle(): void {
    const drags = <T extends HTMLElement>(element: T): T => {
      element.setAttribute("data-tauri-drag-region", "");
      return element;
    };
    const title = drags(
      h(
        "div",
        { class: "title" },
        drags(h("span", { class: "mark" })),
        (monitorFront || active !== null) && drags(h("span", { class: "file" }, monitorFront ? "Resources" : (active?.name ?? ""))),
        drags(h("span", { class: "app-name" }, "vi-scripthook")),
      ),
    );
    const controls = h(
      "div",
      { class: "controls" },
      h("button", { title: "Minimize", onclick: () => void app.minimize() }, icon("minimize", 14)),
      h(
        "button",
        { title: maximized ? "Restore" : "Maximize", onclick: () => void app.toggleMaximize() },
        icon(maximized ? "restore" : "maximize", 11),
      ),
      h("button", { class: "close", title: "Close", onclick: () => void closeWindow() }, icon("x", 14)),
    );
    fill(titleBar, title, gameActions.element, controls);
  }

  async function closeWindow(): Promise<void> {
    // What was typed in the last moments is written before the window goes.
    await saveAll();
    await app.close();
  }

  /** What the editor shows with no file open: the two things to start with. */
  function startScreen(): HTMLElement {
    const choice = (glyph: "file" | "script", title: string, text: string, keys: string, primary: boolean, what: "snippet" | "script") =>
      h(
        "button",
        { class: primary ? "choice primary" : "choice", onclick: () => sidebar.start(what) },
        h("span", { class: "choice-head" }, icon(glyph, 15), h("span", { class: "choice-title" }, title), h("span", { class: "key" }, keys)),
        h("span", { class: "choice-text" }, text),
      );
    return h(
      "div",
      { class: "start" },
      icon("code", 30),
      h("div", { class: "start-title" }, "Nothing to edit yet"),
      h("div", { class: "start-text" }, "Write a snippet to try a command in the game, or a script for the game to run."),
      h(
        "div",
        { class: "choices" },
        choice("file", "New snippet", "Run it with Ctrl+Enter, see what it returns. Nothing stays in the game.", "Ctrl N", true, "snippet"),
        choice("script", "New script", "A folder with main.js that the game loads at every start and reload, and keeps running.", "Ctrl Shift N", false, "script"),
      ),
      h("div", { class: "start-tip" }, icon("tip", 12), "examples\\ in the package has position.js and selftest.js to start from"),
    );
  }

  // The web view's own menu (back, reload, inspect) is no menu of the app's. The editor and the tree have their own.
  window.addEventListener("contextmenu", (event) => event.preventDefault());
  window.addEventListener("keydown", (event) => {
    if (event.ctrlKey && (event.key === "n" || event.key === "N")) {
      event.preventDefault();
      sidebar.start(event.shiftKey ? "script" : "snippet");
      return;
    }
    // By the key and not the letter it types: the keyboard may be set to another alphabet.
    if (event.ctrlKey && event.shiftKey && event.code === "KeyF") {
      event.preventDefault();
      search.open(monitorFront ? null : editor.selected());
      return;
    }
    if (event.ctrlKey && event.key === "Enter" && !event.defaultPrevented) void primaryAction();
  });
  app.onResized(() => {
    void app.isMaximized().then((now) => {
      if (now === maximized) return;
      maximized = now;
      renderTitle();
    });
  });
  window.addEventListener("beforeunload", () => void saveAll());

  render();
  await loadFolders();
  await pollState();
  app.onFilesChanged((change) => void disk.follow(change));
  window.setInterval(() => void pollState(), STATE_EVERY_MS);
  window.setInterval(() => void pollLog(), LOG_EVERY_MS);
  window.setInterval(() => void pollCosts(), COSTS_EVERY_MS);
}

start().catch((reason) => {
  document.body.textContent = `vi-desktop could not start: ${String(reason)}`;
});
