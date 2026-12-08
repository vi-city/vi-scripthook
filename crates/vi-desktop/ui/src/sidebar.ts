import type { Folder, GameState, Place } from "./backend";
import { fill, h, icon, must } from "./dom";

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

type Editing = { kind: "new"; place: Place } | ({ kind: "rename" | "delete" } & FileRef) | null;

const PLACES: Place[] = ["snippets", "scripts"];
const WHAT: Record<Place, { one: string; none: string }> = {
  snippets: { one: "snippet", none: "No snippets yet. The + writes one: code to run in the game when you say." },
  scripts: { one: "script", none: "No scripts. A script is loaded when the game starts, and on a reload." },
};

/** `name`, with the ending a file here has if the person left it out. */
function asFileName(typed: string): string {
  const name = typed.trim();
  return name === "" || name.toLowerCase().endsWith(".js") ? name : `${name}.js`;
}

export function createSidebar(events: SidebarEvents): (view: SidebarView) => void {
  const tree = must<HTMLElement>("#files");
  const folded = new Set<Place>();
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

  function nameInput(place: Place, initial: string, done: (name: string) => Promise<void>): HTMLElement {
    const input = h("input");
    input.value = initial;
    input.spellcheck = false;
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
      input.setSelectionRange(0, initial.replace(/\.js$/i, "").length);
    });
    return h("div", { class: "row file" }, icon("file"), input);
  }

  /** Whether the game has the script loaded, where that can be told: with the game there. */
  function loadedMark(file: FileRef): HTMLElement | false {
    if (file.place !== "scripts" || view.game.state !== "present") return false;
    const loaded = view.game.scripts.includes(file.name);
    const title = loaded
      ? "Loaded in the game"
      : "Not loaded: a reload loads it, and the console says why if it does not";
    return h("span", { class: loaded ? "dot" : "dot hollow", title });
  }

  function fileRow(file: FileRef): HTMLElement {
    const { place, name } = file;
    const isEdited = editing !== null && editing.kind !== "new" && editing.place === place && editing.name === name;
    if (isEdited && editing?.kind === "rename") return nameInput(place, name, (to) => events.rename(file, to));
    if (isEdited && editing?.kind === "delete") {
      return h(
        "div",
        { class: "row file confirm" },
        h("span", { class: "name" }, `Delete ${name}?`),
        h("button", { class: "text-button danger", onclick: () => void attempt(place, events.remove(file)) }, "Delete"),
        h("button", { class: "text-button", onclick: () => edit(null) }, "Keep"),
      );
    }
    const act = (kind: "rename" | "delete", title: string, glyph: "pencil" | "trash") =>
      h(
        "button",
        {
          class: "icon-button",
          title,
          onclick: (event) => {
            event.stopPropagation();
            edit({ kind, place, name });
          },
        },
        icon(glyph, 13),
      );
    const isActive = view.active?.place === place && view.active.name === name;
    const row = h(
      "div",
      { class: isActive ? "row file active" : "row file", onclick: () => events.open(file) },
      icon("file"),
      h("span", { class: "name" }, name),
      loadedMark(file),
      h("span", { class: "row-actions" }, act("rename", "Rename", "pencil"), act("delete", "Delete", "trash")),
    );
    row.setAttribute("role", "button");
    return row;
  }

  function folderRows(place: Place): HTMLElement[] {
    const folder = view.folders[place];
    const open = !folded.has(place);
    const fold = () => {
      if (open) folded.add(place);
      else folded.delete(place);
      render();
    };
    const stop = (act: () => void) => (event: MouseEvent) => {
      event.stopPropagation();
      act();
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
    const add = h(
      "button",
      {
        class: "icon-button",
        title: `New ${WHAT[place].one}`,
        disabled: !folder?.dir,
        onclick: stop(() => {
          folded.delete(place);
          edit({ kind: "new", place });
        }),
      },
      icon("plus", 15),
    );
    const head = h(
      "div",
      { class: "row folder-row", title: folder?.dir ?? "", onclick: fold },
      icon(open ? "chevronDown" : "chevronRight", 14),
      icon(open ? "folderOpen" : "folder", 14),
      h("span", { class: "name" }, place),
      h("span", { class: "folder-actions" }, reload, add),
    );
    head.setAttribute("role", "button");
    if (!open) return [head];

    const rows: HTMLElement[] = [head];
    if (!folder?.dir) {
      const why = "Found the first time the game is seen running: the scripthook says where it is.";
      rows.push(h("div", { class: "hint nested" }, why));
      return rows;
    }
    if (editing?.kind === "new" && editing.place === place) {
      rows.push(nameInput(place, "", (name) => events.create({ place, name })));
    }
    rows.push(...folder.names.map((name) => fileRow({ place, name })));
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
