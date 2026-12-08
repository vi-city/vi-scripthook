import type { Folder, GameState, Place } from "./backend";
import { fill, h, icon, must } from "./dom";

/** A file of one of the two folders, named by its path in it with `/`: `racing/track/layout.js`. */
export type FileRef = { place: Place; name: string };

export type SidebarView = {
  folders: Record<Place, Folder | null>;
  active: FileRef | null;
  game: GameState;
  reloading: boolean;
};

export interface SidebarEvents {
  open(file: FileRef): void;
  /** Each rejects with the reason for the person. */
  create(file: FileRef): Promise<void>;
  rename(file: FileRef, to: string): Promise<void>;
  remove(file: FileRef): Promise<void>;
  reload(): void;
}

/** `inside` is the folder a new file goes into, as the start of its name: `racing/track/`, or "" at the top. */
type Editing = { kind: "new"; place: Place; inside: string } | ({ kind: "rename" | "delete" } & FileRef) | null;

type Branch = { folders: Map<string, Branch>; files: string[] };

const PLACES: Place[] = ["snippets", "scripts"];
const WHAT: Record<Place, { one: string; none: string }> = {
  snippets: { one: "snippet", none: "No snippets yet. The + writes one: code to run in the game when you say." },
  scripts: {
    one: "script",
    none: "No scripts. A script is a .js file here, or a folder with a main.js; the game loads it at start and on a reload.",
  },
};
/** The file of a script that is a folder, the one the game runs. */
const MAIN = "main.js";
const INDENT_PX = 14;

/** `name`, with the ending a file here has if the person left it out. */
function asFileName(typed: string): string {
  const name = typed.trim().replace(/\\/g, "/");
  return name === "" || name.toLowerCase().endsWith(".js") ? name : `${name}.js`;
}

function branches(names: string[]): Branch {
  const top: Branch = { folders: new Map(), files: [] };
  for (const name of names) {
    const parts = name.split("/");
    let branch = top;
    for (const folder of parts.slice(0, -1)) {
      let next = branch.folders.get(folder);
      if (!next) {
        next = { folders: new Map(), files: [] };
        branch.folders.set(folder, next);
      }
      branch = next;
    }
    branch.files.push(name);
  }
  return top;
}

const baseName = (name: string) => name.slice(name.lastIndexOf("/") + 1);
const indented = (row: HTMLElement, depth: number) => {
  row.style.paddingLeft = `${30 + depth * INDENT_PX}px`;
  return row;
};

export function createSidebar(events: SidebarEvents): (view: SidebarView) => void {
  const tree = must<HTMLElement>("#files");
  /** Folders that are closed, as `place/path/`. */
  const folded = new Set<string>();
  let editing: Editing = null;
  let problem: { place: Place; text: string } | null = null;
  let view: SidebarView;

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
  const stop = (act: () => void) => (event: MouseEvent) => {
    event.stopPropagation();
    act();
  };

  function nameInput(place: Place, depth: number, initial: string, done: (name: string) => Promise<void>): HTMLElement {
    const input = h("input");
    input.value = initial;
    input.spellcheck = false;
    input.title = "A / in the name makes a folder: track/layout.js";
    input.addEventListener("keydown", (event) => {
      if (event.key === "Escape") edit(null);
      if (event.key !== "Enter") return;
      const name = asFileName(input.value);
      if (name === "" || name === initial) edit(null);
      else void attempt(place, done(name));
    });
    input.addEventListener("blur", () => {
      // Kept while it shows why the name was refused, so the person can correct it.
      if (problem === null) edit(null);
    });
    queueMicrotask(() => {
      input.focus();
      const stem = initial.replace(/\.js$/i, "");
      input.setSelectionRange(stem.lastIndexOf("/") + 1, stem.length);
    });
    return indented(h("div", { class: "row file" }, icon("file"), input), depth);
  }

  /** Whether the game has the script `name` loaded, where that can be told: with the game there. */
  function loadedMark(name: string): HTMLElement | false {
    if (view.game.state !== "present") return false;
    const loaded = view.game.scripts.includes(name);
    const title = loaded
      ? "Loaded in the game"
      : "Not loaded: a reload loads it, and the console says why if it does not";
    return h("span", { class: loaded ? "dot" : "dot hollow", title });
  }

  function fileRow(file: FileRef, depth: number): HTMLElement {
    const { place, name } = file;
    const isEdited = editing !== null && editing.kind !== "new" && editing.place === place && editing.name === name;
    if (isEdited && editing?.kind === "rename") return nameInput(place, depth, name, (to) => events.rename(file, to));
    if (isEdited && editing?.kind === "delete") {
      return indented(
        h(
          "div",
          { class: "row file confirm" },
          h("span", { class: "name" }, `Delete ${baseName(name)}?`),
          h("button", { class: "text-button danger", onclick: () => void attempt(place, events.remove(file)) }, "Delete"),
          h("button", { class: "text-button", onclick: () => edit(null) }, "Keep"),
        ),
        depth,
      );
    }
    const act = (kind: "rename" | "delete", title: string, glyph: "pencil" | "trash") =>
      h("button", { class: "icon-button", title, onclick: stop(() => edit({ kind, place, name })) }, icon(glyph, 13));
    const isActive = view.active?.place === place && view.active.name === name;
    // A file at the top of the scripts is a script of its own; the files of a folder are its script's.
    const isScript = place === "scripts" && !name.includes("/");
    const row = h(
      "div",
      { class: isActive ? "row file active" : "row file", title: name, onclick: () => events.open(file) },
      icon("file"),
      h("span", { class: "name" }, baseName(name)),
      isScript && loadedMark(name),
      h("span", { class: "row-actions" }, act("rename", "Rename or move", "pencil"), act("delete", "Delete", "trash")),
    );
    row.setAttribute("role", "button");
    return indented(row, depth);
  }

  function newButton(place: Place, inside: string, title: string, disabled = false): HTMLElement {
    const open = () => {
      folded.delete(`${place}/${inside}`);
      edit({ kind: "new", place, inside });
    };
    return h("button", { class: "icon-button", title, disabled, onclick: stop(open) }, icon("plus", 15));
  }

  function branchRows(place: Place, branch: Branch, inside: string, depth: number): HTMLElement[] {
    const rows: HTMLElement[] = [];
    if (editing?.kind === "new" && editing.place === place && editing.inside === inside) {
      rows.push(nameInput(place, depth, "", (name) => events.create({ place, name: inside + name })));
    }
    for (const [folder, below] of [...branch.folders].sort(([a], [b]) => a.localeCompare(b))) {
      const path = `${inside}${folder}/`;
      const open = !folded.has(`${place}/${path}`);
      const isScript = place === "scripts" && depth === 0 && below.files.includes(`${path}${MAIN}`);
      const title = isScript
        ? `The script ${folder}: the game runs its ${MAIN}`
        : place === "scripts" && depth === 0
          ? `Not a script: it has no ${MAIN}`
          : path;
      const row = h(
        "div",
        {
          class: "row folder-row nested",
          title,
          onclick: () => {
            if (open) folded.add(`${place}/${path}`);
            else folded.delete(`${place}/${path}`);
            render();
          },
        },
        icon(open ? "chevronDown" : "chevronRight", 13),
        icon(isScript ? "script" : open ? "folderOpen" : "folder", 14),
        h("span", { class: "name" }, folder),
        isScript && loadedMark(folder),
        h("span", { class: "row-actions" }, newButton(place, path, `New file in ${folder}`)),
      );
      row.setAttribute("role", "button");
      rows.push(indented(row, depth - 1));
      if (open) rows.push(...branchRows(place, below, path, depth + 1));
    }
    rows.push(...branch.files.map((name) => fileRow({ place, name }, depth)));
    return rows;
  }

  function folderRows(place: Place): HTMLElement[] {
    const folder = view.folders[place];
    const open = !folded.has(`${place}/`);
    const fold = () => {
      if (open) folded.add(`${place}/`);
      else folded.delete(`${place}/`);
      render();
    };
    const reload =
      place === "scripts" &&
      h(
        "button",
        {
          class: "icon-button",
          title: "Reload: stop every script and load this folder again (F11 in the game)",
          disabled: view.game.state !== "present" || view.reloading,
          onclick: stop(() => events.reload()),
        },
        icon("reload", 13),
      );
    const head = h(
      "div",
      { class: "row folder-row", title: folder?.dir ?? "", onclick: fold },
      icon(open ? "chevronDown" : "chevronRight", 14),
      icon(open ? "folderOpen" : "folder", 14),
      h("span", { class: "name" }, place),
      h("span", { class: "folder-actions" }, reload, newButton(place, "", `New ${WHAT[place].one}`, !folder?.dir)),
    );
    head.setAttribute("role", "button");
    if (!open) return [head];

    const rows: HTMLElement[] = [head];
    if (!folder?.dir) {
      const why = "Found the first time the game is seen running: the scripthook says where it is.";
      rows.push(h("div", { class: "hint nested" }, why));
      return rows;
    }
    rows.push(...branchRows(place, branches(folder.names), "", 0));
    if (folder.names.length === 0 && editing === null) rows.push(h("div", { class: "hint nested" }, WHAT[place].none));
    if (problem?.place === place) rows.push(h("div", { class: "hint nested problem" }, problem.text));
    return rows;
  }

  function render() {
    fill(
      tree,
      h("div", { class: "section-head" }, h("span", { class: "section-title" }, "FILES")),
      h("div", { class: "list" }, ...PLACES.flatMap(folderRows)),
    );
  }

  return (next) => {
    // A file that is gone cannot be the one being renamed or deleted.
    if (editing && editing.kind !== "new" && !next.folders[editing.place]?.names.includes(editing.name)) editing = null;
    view = next;
    render();
  };
}
