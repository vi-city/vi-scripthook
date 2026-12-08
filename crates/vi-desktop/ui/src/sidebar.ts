import type { Folder, GameState, Place, PlaceInfo } from "./backend";
import { ask } from "./dialog";
import { type Child, fill, h, icon } from "./dom";
import { type Dragged, destination, treeDragging } from "./drag";
import { type MenuItem, showMenu } from "./menu";
import { type Folders, isScripts, leftOut, titleOf, whereOf } from "./places";

/** A file of one of the two folders, named by its path in it with `/`: `racing/track/layout.js`. */
export type FileRef = { place: Place; name: string };

export type SidebarView = {
  /** The places in the tree's order: the snippets, then each folder of scripts. */
  places: PlaceInfo[];
  folders: Folders;
  active: FileRef | null;
  game: GameState;
  /** The snippets that left something running in the game. */
  running: string[];
};

/** Each rejects with the reason for the person. */
export interface SidebarEvents {
  open(file: FileRef): void;
  createFile(file: FileRef): Promise<void>;
  createFolder(place: Place, folder: string): Promise<void>;
  /** A folder at the top of the scripts with an empty `main.js`. */
  createScript(name: string): Promise<void>;
  rename(file: FileRef, to: string): Promise<void>;
  renameFolder(place: Place, from: string, to: string): Promise<void>;
  remove(file: FileRef): Promise<void>;
  removeFolder(place: Place, folder: string): Promise<void>;
  turn(script: string, on: boolean): Promise<void>;
  reloadScript(script: string): Promise<void>;
  copyPath(place: Place, path: string): void;
}

/** What is being typed in the tree, and where: a new file, folder or script, or a new name. */
type Editing =
  | { kind: "file" | "folder"; place: Place; inside: string }
  | { kind: "script" }
  | { kind: "rename"; place: Place; path: string; folder: boolean }
  | { kind: "delete"; file: FileRef }
  | null;

type Branch = { folders: Map<string, Branch>; files: string[] };

/** The file of a script that is a folder, the one the game runs. */
const MAIN = "main.js";
/** The left padding of a place's own row, `snippets` or `scripts`. */
const HEAD_PX = 8;
/** A chevron, 14px, and the 6px gap after it. */
const INDENT_PX = 20;
/** Set once the person has asked not to be warned before main.js is renamed or deleted. */
const NO_MAIN_WARNING = "vi-desktop.no-main-warning";
/** Set once the person has asked not to be warned before a script of one file is moved into another script. */
const NO_JOIN_WARNING = "vi-desktop.no-join-warning";

/** `name`, with the ending a file here has if the person left it out. */
function asFileName(typed: string): string {
  const name = typed.trim().replace(/\\/g, "/");
  return name === "" || name.toLowerCase().endsWith(".js") ? name : `${name}.js`;
}

const asFolderName = (typed: string) => typed.trim().replace(/\\/g, "/").replace(/\/+$/, "");
const baseName = (path: string) => path.slice(path.lastIndexOf("/") + 1);
/** The folders a path is in, with its `/`: `racing/track/` for `racing/track/layout.js`, "" at the top. */
const parentOf = (path: string) => path.slice(0, path.lastIndexOf("/") + 1);

function branches(folder: Folder): Branch {
  const top: Branch = { folders: new Map(), files: [] };
  const reach = (path: string[]) => {
    let branch = top;
    for (const part of path) {
      let next = branch.folders.get(part);
      if (!next) {
        next = { folders: new Map(), files: [] };
        branch.folders.set(part, next);
      }
      branch = next;
    }
    return branch;
  };
  for (const path of folder.folders) reach(path.split("/"));
  for (const name of folder.names) reach(name.split("/").slice(0, -1)).files.push(name);
  return top;
}

// Each level moves a row by the chevron and its gap, so a child's chevron sits under its parent's icon.
const indented = (row: HTMLElement, depth: number) => {
  row.style.paddingLeft = `${HEAD_PX + (depth + 1) * INDENT_PX}px`;
  return row;
};
/** What is told at the end of a row, kept in view at the edge of the sidebar however far the tree is scrolled. */
const marks = (...children: Child[]) => h("span", { class: "marks" }, ...children);
/** Where a file's chevron would be, so that its icon lines up with those of the folders beside it. */
const noChevron = () => h("span", { class: "chevron-slot" });

export interface Sidebar {
  render(view: SidebarView): void;
  /** Starts a new file (a snippet) or a new script, as Ctrl+N and Ctrl+Shift+N do. */
  start(what: "snippet" | "script"): void;
  /** Shows what a frame costs, in milliseconds: a script by its name, a snippet as `snippet:` and its file. */
  showCosts(costs: Map<string, number> | null): void;
}

export function createSidebar(host: HTMLElement, events: SidebarEvents): Sidebar {
  /** Folders that are closed, as `place/path/`. */
  const folded = new Set<string>();
  let editing: Editing = null;
  let problem: { place: Place; text: string } | null = null;
  let view: SidebarView;
  let costs: Map<string, number> | null = null;

  const edit = (next: Editing) => {
    editing = next;
    problem = null;
    render();
  };
  const attempt = (place: Place, work: Promise<void>) =>
    work.then(
      () => edit(null),
      (reason) => {
        problem = { place, text: String(reason) };
        render();
      },
    );

  /** Whether a script that is one file may become a file of the script `into`: a warning first, unless turned off. */
  async function scriptMayJoin(script: string, into: string): Promise<boolean> {
    if (localStorage.getItem(NO_JOIN_WARNING) === "yes") return true;
    const owner = into.split("/")[0] ?? into;
    const answer = await ask({
      title: `Move ${script} into ${owner}?`,
      body: `${script} is a script of its own. In ${into} it is a file of ${owner}: the game no longer runs it by itself, and scripts that import script:${script.replace(/\.js$/, "")} do not load.`,
      confirm: `Move ${script}`,
      keep: "Keep it",
      check: "Don't warn me about this again",
    });
    if (answer.confirmed && answer.checked) localStorage.setItem(NO_JOIN_WARNING, "yes");
    return answer.confirmed;
  }

  /** Moves what was dragged into the folder `into`, after the warnings a rename would give. */
  async function moveTo(dragged: Dragged, into: string): Promise<void> {
    const to = destination(dragged, into);
    if (to === null) return;
    const { place, path } = dragged;
    if (dragged.folder) {
      await attempt(place, events.renameFolder(place, path, to));
      return;
    }
    const file = { place, name: path };
    if (isMain(file) && !(await mainMayGo(path.split("/")[0] ?? "", "Move"))) return;
    if (isScripts(place) && !path.includes("/") && into !== "" && !(await scriptMayJoin(path, into))) return;
    await attempt(place, events.rename(file, to));
  }

  /** Whether main.js may go: a warning first, unless the person asked for none. */
  async function mainMayGo(script: string, what: "Rename" | "Delete" | "Move"): Promise<boolean> {
    if (localStorage.getItem(NO_MAIN_WARNING) === "yes") return true;
    const answer = await ask({
      title: `${what} ${script}/${MAIN}?`,
      body: `${MAIN} is the file the game runs. Without it, ${script} is a folder and no longer a script: the game skips it on the next reload, and scripts that import script:${script} do not load.`,
      confirm: `${what} ${MAIN}`,
      keep: "Keep it",
      danger: what === "Delete",
      check: `Don't warn me about ${MAIN} again`,
    });
    if (answer.confirmed && answer.checked) localStorage.setItem(NO_MAIN_WARNING, "yes");
    return answer.confirmed;
  }
  const isMain = (file: FileRef) =>
    isScripts(file.place) && file.name.split("/").length === 2 && baseName(file.name) === MAIN;

  function nameInput(
    place: Place,
    depth: number,
    glyph: "file" | "newFolder" | "script",
    start: string,
    placeholder: string,
    done: (typed: string) => Promise<void>,
  ): HTMLElement {
    const input = h("input");
    input.value = start;
    input.placeholder = placeholder;
    input.spellcheck = false;
    input.addEventListener("keydown", (event) => {
      event.stopPropagation();
      if (event.key === "Escape") edit(null);
      if (event.key !== "Enter") return;
      if (input.value.trim() === "" || input.value === start) edit(null);
      else void attempt(place, done(input.value));
    });
    input.addEventListener("blur", () => {
      // Kept while it shows why the name was refused, so the person can correct it.
      if (problem === null) edit(null);
    });
    queueMicrotask(() => {
      input.focus();
      const stem = start.replace(/\.js$/i, "");
      input.setSelectionRange(stem.lastIndexOf("/") + 1, stem.length);
    });
    return indented(h("div", { class: "row file" }, noChevron(), icon(glyph, 14), input), depth);
  }

  /** The state a script is in, as a mark at the end of its row. */
  /** Where `paintCosts` writes what a frame costs the script. */
  function scriptCost(script: string): HTMLElement {
    const cost = h("span", { class: "cost", title: "Milliseconds a frame" });
    cost.dataset.script = script;
    return cost;
  }

  /** Written into the rows as they are: the costs change twice a second, and a name being typed is left alone. */
  function paintCosts(): void {
    const most = costs && costs.size > 0 ? Math.max(...costs.values()) : 0;
    for (const place of host.querySelectorAll<HTMLElement>(".cost")) {
      const cost = costs?.get(place.dataset.script ?? "");
      place.textContent = cost === undefined ? "" : cost.toFixed(2);
      place.classList.toggle("most", cost !== undefined && cost > 0 && cost === most);
    }
  }

  function scriptMark(script: string, folder: Folder): HTMLElement | false {
    if (folder.off.includes(script)) return h("span", { class: "badge" }, icon("powerOff", 11), "off");
    if (view.game.state !== "present") return false;
    const loaded = view.game.scripts.includes(script);
    const title = loaded ? "Loaded in the game" : "Not loaded: the console says why";
    return h("span", { class: loaded ? "dot" : "dot hollow", title });
  }

  /** The `…` of a row, which opens its menu, as a right click does. */
  function withMenu(row: HTMLElement, items: () => MenuItem[]): HTMLElement {
    const more = h("button", { class: "icon-button more", title: "More" }, icon("more", 14));
    more.addEventListener("click", (event) => {
      event.stopPropagation();
      const box = more.getBoundingClientRect();
      showMenu(box.left, box.bottom + 4, items());
    });
    row.addEventListener("contextmenu", (event) => {
      event.preventDefault();
      showMenu(event.clientX, event.clientY, items());
    });
    // Before the marks, which stay where they are when it shows.
    (row.querySelector(":scope > .marks") ?? row.appendChild(marks())).prepend(more);
    row.tabIndex = 0;
    return row;
  }

  function creating(place: Place, inside: string): MenuItem[] {
    return [
      { icon: "newFile", label: "New file", run: () => edit({ kind: "file", place, inside }) },
      { icon: "newFolder", label: "New folder", run: () => edit({ kind: "folder", place, inside }) },
    ];
  }

  /** Turning a script off and on and loading it again; none of it for a script the game does not take. */
  function scriptItems(place: Place, script: string, folder: Folder): MenuItem[] {
    if (leftOut(view.places, view.folders, place, script) !== null) return [];
    const off = folder.off.includes(script);
    return [
      off
        ? { icon: "power", label: "Turn on", run: () => void attempt(place, events.turn(script, true)) }
        : { icon: "power", label: "Turn off", run: () => void attempt(place, events.turn(script, false)) },
      {
        icon: "reload",
        label: `Reload ${script}`,
        disabled: off || view.game.state !== "present",
        run: () => void attempt(place, events.reloadScript(script)),
      },
      "separator",
    ];
  }

  async function renameFile(file: FileRef): Promise<void> {
    if (isMain(file) && !(await mainMayGo(file.name.split("/")[0] ?? "", "Rename"))) return;
    edit({ kind: "rename", place: file.place, path: file.name, folder: false });
  }

  async function deleteFile(file: FileRef): Promise<void> {
    if (!isMain(file)) {
      edit({ kind: "delete", file });
      return;
    }
    if (await mainMayGo(file.name.split("/")[0] ?? "", "Delete")) void attempt(file.place, events.remove(file));
  }

  function fileRow(file: FileRef, depth: number, folder: Folder): HTMLElement {
    const { place, name } = file;
    if (editing?.kind === "rename" && !editing.folder && editing.place === place && editing.path === name) {
      // The name alone is typed; a `/` in it still moves the file, from the folder it is in.
      return nameInput(place, depth, "file", baseName(name), "", (to) => events.rename(file, parentOf(name) + asFileName(to)));
    }
    if (editing?.kind === "delete" && editing.file.place === place && editing.file.name === name) {
      return indented(
        h(
          "div",
          { class: "row file confirm" },
          noChevron(),
          h("span", { class: "name" }, `Delete ${baseName(name)}?`),
          h("button", { class: "text-button danger", onclick: () => void attempt(place, events.remove(file)) }, "Delete"),
          h("button", { class: "text-button", onclick: () => edit(null) }, "Keep"),
        ),
        depth,
      );
    }
    const isActive = view.active?.place === place && view.active.name === name;
    // A file at the top of a folder of scripts is a script of its own.
    const isScript = isScripts(place) && !name.includes("/");
    const out = isScript ? leftOut(view.places, view.folders, place, name) : null;
    const row = h(
      "div",
      {
        class: `row file${isActive ? " active" : ""}${out === null ? "" : " left-out"}`,
        title: baseName(name),
        onclick: () => events.open(file),
      },
      noChevron(),
      icon("file"),
      h("span", { class: "name" }, baseName(name)),
      marks(
        isScript && scriptCost(name),
        place === "snippets" && scriptCost(`snippet:${name}`),
        place === "snippets" && view.running.includes(name) && h("span", { class: "dot", title: "Still running in the game" }),
        out !== null && h("span", { class: "note" }, out),
        isScript && out === null && scriptMark(name, folder),
      ),
    );
    row.setAttribute("role", "button");
    row.dataset.place = place;
    row.dataset.file = name;
    row.dataset.drag = "";
    const items = (): MenuItem[] => [
      ...(isScript ? scriptItems(place, name, folder) : []),
      { icon: "pencil", label: "Rename", key: "F2", run: () => void renameFile(file) },
      { icon: "copy", label: "Copy path", run: () => events.copyPath(place, name) },
      "separator",
      { icon: "trash", label: "Delete", key: "Del", danger: true, run: () => void deleteFile(file) },
    ];
    return indented(withMenu(row, items), depth);
  }

  function folderRow(place: Place, path: string, below: Branch, depth: number, folder: Folder): HTMLElement {
    const name = baseName(path);
    if (editing?.kind === "rename" && editing.folder && editing.place === place && editing.path === path) {
      return nameInput(place, depth - 1, "newFolder", name, "", (to) =>
        events.renameFolder(place, path, parentOf(path) + asFolderName(to)),
      );
    }
    const empty = below.files.length === 0 && below.folders.size === 0;
    const open = !empty && !folded.has(`${place}/${path}/`);
    const atTop = isScripts(place) && depth === 1;
    const isScript = atTop && below.files.includes(`${path}/${MAIN}`);
    const out = isScript ? leftOut(view.places, view.folders, place, name) : null;
    const note = out ?? (empty ? "empty" : atTop && !isScript ? `no ${MAIN}: not run` : null);
    const row = h(
      "div",
      {
        class: out === null ? "row folder-row nested" : "row folder-row nested left-out",
        title: isScript ? `The script ${name}: the game runs its ${MAIN}` : name,
        onclick: () => {
          if (open) folded.add(`${place}/${path}/`);
          else folded.delete(`${place}/${path}/`);
          render();
        },
      },
      icon(open ? "chevronDown" : "chevronRight", 14),
      icon(isScript ? "script" : open ? "folderOpen" : "folder", 14),
      h("span", { class: "name" }, name),
      marks(
        note !== null && h("span", { class: "note" }, note),
        isScript && scriptCost(name),
        isScript && out === null && scriptMark(name, folder),
      ),
    );
    row.setAttribute("role", "button");
    row.dataset.place = place;
    row.dataset.folder = path;
    // A script that is a folder stays at the top: anywhere else it would be a folder and no longer a script.
    if (!isScript) row.dataset.drag = "";
    const items = (): MenuItem[] => [
      ...(isScript ? scriptItems(place, name, folder) : []),
      ...creating(place, `${path}/`),
      "separator",
      { icon: "pencil", label: "Rename", key: "F2", run: () => edit({ kind: "rename", place, path, folder: true }) },
      { icon: "copy", label: "Copy path", run: () => events.copyPath(place, path) },
      "separator",
      {
        icon: "trash",
        label: "Delete",
        key: "Del",
        danger: true,
        run: () => void attempt(place, events.removeFolder(place, path)),
      },
    ];
    return indented(withMenu(row, items), depth - 1);
  }

  function inputRows(place: Place, inside: string, depth: number): HTMLElement[] {
    if (editing?.kind === "script") {
      if (place !== "scripts" || inside !== "") return [];
      return [nameInput(place, depth, "script", "", "script name", (typed) => events.createScript(asFolderName(typed)))];
    }
    if (!editing || (editing.kind !== "file" && editing.kind !== "folder")) return [];
    if (editing.place !== place || editing.inside !== inside) return [];
    if (editing.kind === "file") {
      const make = (typed: string) => events.createFile({ place, name: inside + asFileName(typed) });
      return [nameInput(place, depth, "file", "", "file name", make)];
    }
    const make = (typed: string) => events.createFolder(place, inside + asFolderName(typed));
    return [nameInput(place, depth, "newFolder", "", "folder name", make)];
  }

  function branchRows(place: Place, branch: Branch, inside: string, depth: number, folder: Folder): HTMLElement[] {
    const rows = inputRows(place, inside, depth);
    for (const [name, below] of [...branch.folders].sort(([a], [b]) => a.localeCompare(b))) {
      const path = inside + name;
      rows.push(folderRow(place, path, below, depth + 1, folder));
      if (!folded.has(`${place}/${path}/`)) rows.push(...branchRows(place, below, `${path}/`, depth + 1, folder));
    }
    rows.push(...branch.files.map((name) => fileRow({ place, name }, depth, folder)));
    return rows;
  }

  function placeRows(info: PlaceInfo): HTMLElement[] {
    const place = info.place;
    const folder = view.folders[place] ?? null;
    // A folder of scripts after the first is called by its own name, with where it is beside it.
    const more = place !== "snippets" && place !== "scripts";
    const open = !folded.has(`${place}/`);
    const plus = h(
      "button",
      { class: "icon-button", title: "New file or folder", disabled: !folder?.dir },
      icon("plus", 15),
    );
    plus.addEventListener("click", (event) => {
      event.stopPropagation();
      folded.delete(`${place}/`);
      const box = plus.getBoundingClientRect();
      showMenu(box.left, box.bottom + 4, creating(place, ""));
    });
    const toggle = () => {
      if (open) folded.add(`${place}/`);
      else folded.delete(`${place}/`);
      render();
    };
    const head = h(
      "div",
      { class: "row folder-row place-head", title: folder?.dir ?? "", onclick: toggle },
      icon(open ? "chevronDown" : "chevronRight", 14),
      icon(open ? "folderOpen" : "folder", 14),
      h("span", { class: "name" }, titleOf(info)),
      more && h("span", { class: "where" }, whereOf(info)),
      h("span", { class: "folder-actions" }, plus),
    );
    head.setAttribute("role", "button");
    head.dataset.place = place;
    head.dataset.root = "";
    if (!open) return [head];
    if (!folder?.dir) return [head, h("div", { class: "hint nested" }, "Found once the game has run")];
    const rows: HTMLElement[] = [head, ...branchRows(place, branches(folder), "", 0, folder)];
    if (rows.length === 1) rows.push(h("div", { class: "hint nested" }, "empty"));
    if (problem?.place === place) rows.push(h("div", { class: "hint nested problem" }, problem.text));
    return rows;
  }

  // Kept across renders, so that where it is scrolled to stays.
  const list = h("div", { class: "list" });
  const tree = h("div", { class: "tree" });
  list.append(tree);
  fill(host, h("div", { class: "section-head" }, h("span", { class: "section-title" }, "FILES")), list);
  // The rows of `snippets` and `scripts` stay as wide as the sidebar, so that their buttons are in view however far
  // the tree is scrolled sideways.
  new ResizeObserver(() => list.style.setProperty("--tree-view", `${list.clientWidth}px`)).observe(list);

  const dragging = treeDragging(tree, (dragged, into) => void moveTo(dragged, into));

  function render() {
    fill(tree, ...view.places.flatMap(placeRows));
    paintCosts();
    dragging.paint();
  }

  // F2 and Delete act on the row that has the focus, as its menu does.
  host.addEventListener("keydown", (event) => {
    const row = (event.target as HTMLElement).closest<HTMLElement>(".row");
    const place = row?.dataset.place as Place | undefined;
    if (!row || !place || (event.key !== "F2" && event.key !== "Delete")) return;
    event.preventDefault();
    const file = row.dataset.file;
    const path = row.dataset.folder;
    if (file !== undefined) {
      void (event.key === "F2" ? renameFile({ place, name: file }) : deleteFile({ place, name: file }));
    } else if (path !== undefined && event.key === "F2") {
      edit({ kind: "rename", place, path, folder: true });
    } else if (path !== undefined) {
      void attempt(place, events.removeFolder(place, path));
    }
  });

  return {
    render(next) {
      // A file that is gone cannot be the one being deleted.
      if (editing?.kind === "delete" && !next.folders[editing.file.place]?.names.includes(editing.file.name)) {
        editing = null;
      }
      view = next;
      render();
    },
    showCosts(next) {
      costs = next;
      paintCosts();
    },
    start(what) {
      if (what === "snippet") {
        folded.delete("snippets/");
        edit({ kind: "file", place: "snippets", inside: "" });
      } else {
        folded.delete("scripts/");
        edit({ kind: "script" });
      }
    },
  };
}
