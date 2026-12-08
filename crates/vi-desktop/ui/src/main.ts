import "@fontsource/ibm-plex-sans/400.css";
import "@fontsource/ibm-plex-sans/500.css";
import "@fontsource/ibm-plex-sans/600.css";
import "@fontsource/jetbrains-mono/400.css";
import "@fontsource/jetbrains-mono/400-italic.css";
import "@fontsource/jetbrains-mono/500.css";
import "./style.css";

import { type Backend, type Folder, type GameState, type Place, backend, inTheApp } from "./backend";
import { fill, h, icon, must } from "./dom";
import { type Editor, type Position, createEditor, editorReady } from "./editor";
import { type ResultView, createConsole, createResult } from "./output";
import { type FileRef, createSidebar } from "./sidebar";

const RUN_TIMEOUT_MS = 10_000;
const SAVE_AFTER_MS = 400;
const STATE_EVERY_MS = 1000;
const LOG_EVERY_MS = 250;
const PIPE = "\\\\.\\pipe\\vi-scripthook";

/** What the editor and the pending saves know a file by: its path from `mods`. */
const key = (file: FileRef) => `${file.place}/${file.name}`;
/** Where a tab's file is: `scripts\racing\` before `main.js`. */
const where = (file: FileRef) => {
  const folders = file.name.slice(0, file.name.lastIndexOf("/") + 1).replace(/\//g, "\\");
  return (file.place === "scripts" ? "scripts\\" : "") + folders;
};
const same = (one: FileRef | null, other: FileRef | null) =>
  one !== null && other !== null && one.place === other.place && one.name === other.name;

async function start(): Promise<void> {
  const app: Backend = await backend();
  const tabs = must<HTMLElement>("#tabs");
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
  const statusBar = must<HTMLElement>("#status-bar");
  const titleBar = must<HTMLElement>("#title-bar");

  let game: GameState = { state: "absent" };
  const folders: Record<Place, Folder | null> = { snippets: null, scripts: null };
  let open: FileRef[] = [];
  let active: FileRef | null = null;
  let position: Position = { line: 1, column: 1 };
  let running = false;
  let reloading = false;
  let result: ResultView = { kind: "idle" };
  const saves = new Map<string, { file: FileRef; timer: number; text: string }>();

  await editorReady();
  const console_ = createConsole();
  const showResult = createResult((line) => editor.revealLine(line));
  const editor: Editor = createEditor(must<HTMLElement>("#editor"), await app.declarations(), {
    changed: (fileKey, text) => {
      const file = open.find((candidate) => key(candidate) === fileKey);
      if (file) saveSoon(file, text);
    },
    navigate: (fileKey, at) => {
      // A key is the place, then the file's path in it.
      const slash = fileKey.indexOf("/");
      const place = fileKey.slice(0, slash);
      if (place !== "snippets" && place !== "scripts") return;
      void openFile({ place, name: fileKey.slice(slash + 1) }).then(() => editor.reveal(at));
    },
    moved: (next) => {
      position = next;
      renderStatus();
    },
    run: () => void primaryAction(),
  });
  const showSidebar = createSidebar({
    open: (file) => void openFile(file),
    create: async (file) => {
      await app.create(file.place, file.name);
      await loadFolders();
      await openFile(file);
    },
    rename: async (file, to) => {
      await saveNow(file);
      await app.rename(file.place, file.name, to);
      const renamed = { place: file.place, name: to };
      open = open.map((candidate) => (same(candidate, file) ? renamed : candidate));
      if (same(active, file)) active = renamed;
      editor.rename(key(file), key(renamed));
      await loadFolders();
    },
    remove: async (file) => {
      forgetSave(file);
      await app.remove(file.place, file.name);
      closeTab(file);
      await loadFolders();
    },
    reload: () => void reload(),
  });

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
    await app.write(file.place, file.name, pending.text).catch(failed(`${file.name} was not saved`));
  }
  function forgetSave(file: FileRef): void {
    window.clearTimeout(saves.get(key(file))?.timer);
    saves.delete(key(file));
  }
  const saveAll = () => Promise.all([...saves.values()].map((pending) => saveNow(pending.file)));

  // Files and tabs

  async function loadFolders(): Promise<void> {
    for (const place of ["snippets", "scripts"] as const) {
      folders[place] = await app.folder(place).catch((reason) => {
        failed(`The ${place} folder could not be read`)(reason);
        return folders[place];
      });
    }
    render();
    await knowScripts();
  }

  /** Every script's files, given to the checker, so that what one imports from another is checked and completed. */
  async function knowScripts(): Promise<void> {
    const names = folders.scripts?.names ?? [];
    const known = new Set([...names.map((name) => key({ place: "scripts", name })), ...open.map(key)]);
    editor.keepOnly(known);
    for (const name of names) {
      const file: FileRef = { place: "scripts", name };
      // Not read again if open: what is typed there is newer than the file.
      if (open.some((candidate) => same(candidate, file)) || editor.knows(key(file))) continue;
      const text = await app.read("scripts", name).catch(() => null);
      if (text !== null) editor.know(key(file), text);
    }
  }
  async function openFile(file: FileRef): Promise<void> {
    if (!open.some((candidate) => same(candidate, file))) {
      const text = await app.read(file.place, file.name).catch(failed(`${file.name} could not be opened`));
      if (text === undefined) return;
      open.push(file);
      editor.show(key(file), text);
    } else editor.show(key(file));
    active = file;
    render();
  }
  function closeTab(file: FileRef): void {
    void saveNow(file);
    const at = open.findIndex((candidate) => same(candidate, file));
    if (at < 0) return;
    open.splice(at, 1);
    editor.close(key(file));
    if (same(active, file)) {
      active = open[Math.min(at, open.length - 1)] ?? null;
      editor.show(active && key(active));
    }
    render();
  }

  // The game

  /** Ctrl+Enter and the button beside the tabs: a snippet is run, a script is loaded by a reload. */
  async function primaryAction(): Promise<void> {
    if (active?.place === "scripts") await reload();
    else await run();
  }

  async function run(): Promise<void> {
    const code = editor.code();
    if (!code || active === null || running) return;
    const ranFile = active;
    const name = ranFile.name;
    running = true;
    result = { kind: "running", name };
    editor.markError(null);
    console_.mark("run", code.firstLine === 1 ? name : `${name}, from line ${code.firstLine}`);
    render();
    const ran = await app.run(code.source, RUN_TIMEOUT_MS).catch((reason) => ({
      outcome: "failed" as const,
      text: String(reason),
      line: null,
      ms: 0,
    }));
    running = false;
    result = { kind: "done", run: ran, firstLine: code.firstLine };
    if (ran.line !== null && same(active, ranFile)) editor.markError(code.firstLine + ran.line - 1);
    const said: Record<typeof ran.outcome, [Parameters<typeof console_.mark>[0], string]> = {
      returned: ["ok", `returned in ${ran.ms} ms`],
      threw: ["bad", `threw after ${ran.ms} ms`],
      rejected: ["bad", "does not compile"],
      running: ["wait", `still running after ${ran.ms} ms`],
      stopped: ["wait", "stopped by a reload"],
      not_ticking: ["wait", ran.text],
      no_game: ["bad", ran.text],
      failed: ["bad", ran.text],
    };
    console_.mark(...said[ran.outcome]);
    render();
  }

  async function reload(): Promise<void> {
    if (reloading) return;
    reloading = true;
    render();
    // The game loads what is on disk.
    await saveAll();
    const edited = active?.place === "scripts" ? active.name : null;
    await app.reload().then((scripts) => {
      console_.mark("ok", scripts.length ? `reloaded: ${scripts.join(", ")}` : "reloaded: no scripts");
      if (edited !== null && !scripts.includes(edited)) {
        notice(`${edited} did not load: the console says why.`, true);
      } else notice(null);
    }, failed("The scripts were not reloaded"));
    reloading = false;
    await pollState();
  }

  async function install(replace: boolean): Promise<void> {
    if (active?.place !== "snippets") return;
    const name = active.name;
    await saveNow(active);
    const installed = await app.install(name, replace).catch(failed(`${name} was not installed`));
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
    // The folders are found through the game.
    if (game.state === "present" && (before !== "present" || !folders.scripts?.dir)) await loadFolders();
    if (game.state !== "present" && result.kind === "idle") result = { kind: "absent" };
    if (game.state === "present" && result.kind === "absent") result = { kind: "idle" };
    console_.setEmpty(
      game.state === "present"
        ? "No lines yet. What scripts print appears here."
        : "No log yet. The scripthook's lines appear here once the game is connected.",
    );
    // The frame changes with every look, and only the status bar shows it: the rest is drawn again only when it
    // has something new to show, so that a name being typed in the sidebar is left alone.
    const shown = JSON.stringify({ ...game, frame: null });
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
  let pollingLog = false;
  async function pollLog(): Promise<void> {
    if (pollingLog || game.state !== "present") return;
    pollingLog = true;
    const log = await app.log(after).catch(() => null);
    pollingLog = false;
    if (!log) return;
    if (log.last < after) {
      // The numbers start over with the game.
      console_.mark("wait", "the game was started again");
      after = 0;
      seenLog = false;
      return;
    }
    if (log.lost) console_.mark("wait", "older lines were dropped before they could be shown");
    console_.append(log.lines, seenLog);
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
        return h(
          "div",
          {
            class: same(file, active) ? "tab active" : "tab",
            title: `${file.place}\\${file.name}`,
            onclick: () => void openFile(file),
          },
          icon("file"),
          h("span", {}, h("span", { class: "where" }, where(file)), file.name.slice(file.name.lastIndexOf("/") + 1)),
          close,
        );
      }),
    );
    // Only when another tab becomes the active one: tabs the person scrolled away are left where they are.
    const activeKey = active && key(active);
    if (activeKey !== shownTab) tabs.querySelector(".tab.active")?.scrollIntoView({ block: "nearest", inline: "nearest" });
    shownTab = activeKey;
    const present = game.state === "present";
    const nothing = active === null;
    const forScript = active?.place === "scripts";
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
        title: forScript ? "Save, stop every script and load the scripts folder again" : "Run in the game",
        disabled: !present || nothing || running || reloading,
        onclick: () => void primaryAction(),
      },
      icon(forScript ? "reload" : "play", 13),
      forScript ? "Reload scripts" : "Run",
      h("span", { class: "key" }, "Ctrl ↵"),
    );
    fill(actions, !forScript && installButton, primary);
    editorEmpty.hidden = !nothing;
    if (nothing) {
      const known = folders.snippets?.dir || folders.scripts?.dir;
      fill(editorEmpty, known ? "Open a file from the left, or write a new one with +." : "No file is open.");
    }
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
        stat("scripts", `${game.scripts.length} loaded`),
      );
    }
    if (!inTheApp) left.append(h("span", { class: "stat" }, "stand-in data: not the app"));
    const right = h(
      "div",
      { class: "group right" },
      active !== null && h("span", {}, `Ln ${position.line}, Col ${position.column}`),
      h("span", {}, "JavaScript"),
      h("span", { class: "mono" }, PIPE),
    );
    fill(statusBar, left, right);
  }

  function render(): void {
    showSidebar({ folders, active, game, reloading });
    renderTabs();
    showResult(result);
    renderStatus();
    const title = active === null ? "vi-scripthook" : `${active.name} — vi-scripthook`;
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
        active !== null && drags(h("span", { class: "file" }, active.name)),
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
    fill(titleBar, title, controls);
  }

  async function closeWindow(): Promise<void> {
    // What was typed in the last moments is written before the window goes.
    await saveAll();
    await app.close();
  }

  window.addEventListener("keydown", (event) => {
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
  window.setInterval(() => void pollState(), STATE_EVERY_MS);
  window.setInterval(() => void pollLog(), LOG_EVERY_MS);
}

start().catch((reason) => {
  document.body.textContent = `vi-desktop could not start: ${String(reason)}`;
});
