// The search of every file, over the window: what is typed is looked for in the text files of the snippets and of
// every folder of scripts, and a match opens its file at its place. The Rust half does the looking (`search.rs`).

import type { Found, FoundIn, Match, Place, Query } from "./backend";
import { fill, h, icon } from "./dom";
import { glyphOf } from "./kinds";
import type { FileRef } from "./sidebar";

/** How long after the last key the search is made: in milliseconds. */
const SEARCH_AFTER_MS = 150;

export interface SearchEvents {
  /** It rejects with what is wrong with the query, for the person. */
  search(query: Query): Promise<Found>;
  open(file: FileRef, at: Match): void;
  /** What a place is called in the tree. */
  placed(place: Place): string;
}

export interface Search {
  /** Shows the search, with `text` to look for if there is some: what is selected in the editor. */
  open(text: string | null): void;
}

type Option = "case" | "word" | "pattern";
/** The keys that turn an option, held with Alt. */
const BY_KEY: Record<string, Option | undefined> = { KeyC: "case", KeyW: "word", KeyR: "pattern" };
const OPTIONS: [Option, string, string][] = [
  ["case", "Aa", "Match case (Alt+C)"],
  ["word", "ab", "Whole word (Alt+W)"],
  ["pattern", ".*", "Regular expression (Alt+R)"],
];

export function createSearch(host: HTMLElement, events: SearchEvents): Search {
  const query: Query = { text: "", case: false, word: false, pattern: false };
  let found: Found = { files: [], more: false };
  let problem: string | null = null;
  /** Which match is picked, counted through the files. */
  let picked = 0;
  /** The searches asked for so far: an answer to any but the last is of what is no longer typed. */
  let asked = 0;
  let timer: number | undefined;

  const input = h("input");
  input.placeholder = "Search in every file";
  input.spellcheck = false;
  const count = h("span", { class: "count" });
  const options = h("div", { class: "options" });
  const results = h("div", { class: "results" });
  const scope = h("span", { class: "scope" });
  const hint = (keys: string, what: string) => h("span", { class: "hint" }, h("span", { class: "key" }, keys), what);
  const box = h(
    "div",
    { class: "search" },
    h("div", { class: "query" }, icon("search", 15), input, count, options),
    results,
    h("div", { class: "hints" }, scope, hint("↑ ↓", "Move"), hint("Enter", "Open"), hint("Esc", "Close")),
  );
  host.append(box);

  const matches = () => found.files.flatMap((file) => file.matches.map((match) => ({ file, match })));
  const close = () => {
    host.hidden = true;
  };

  function choose(at: number): void {
    const chosen = matches()[at];
    if (!chosen) return;
    close();
    events.open({ place: chosen.file.place, name: chosen.file.name }, chosen.match);
  }

  function fileRows(file: FoundIn, first: number): HTMLElement[] {
    const head = h(
      "div",
      { class: "file" },
      icon(glyphOf(file.name)),
      h("span", { class: "name" }, file.name),
      h("span", { class: "place" }, events.placed(file.place)),
      h("span", { class: "number" }, String(file.matches.length)),
    );
    const rows = file.matches.map((match, at) =>
      h(
        "div",
        { class: first + at === picked ? "match picked" : "match", onclick: () => choose(first + at) },
        h("span", { class: "line" }, String(match.line)),
        h("span", { class: "text" }, match.before, h("mark", {}, match.found), match.after),
      ),
    );
    return [head, ...rows];
  }

  function render(): void {
    fill(
      options,
      ...OPTIONS.map(([option, label, title]) =>
        h("button", { class: query[option] ? "option on" : "option", title, onclick: () => toggle(option) }, label),
      ),
    );
    const total = matches().length;
    const files = found.files.length;
    count.textContent =
      total === 0 ? "" : `${found.more ? "the first " : ""}${total} in ${files} file${files === 1 ? "" : "s"}`;
    scope.textContent = "The text files of snippets and of every folder of scripts";
    if (problem !== null) fill(results, h("div", { class: "nothing problem" }, problem));
    else if (query.text === "") fill(results, h("div", { class: "nothing" }, "Type what to look for."));
    else if (total === 0) fill(results, h("div", { class: "nothing" }, `Nothing matches ${query.text}.`));
    else {
      let first = 0;
      const rows = found.files.flatMap((file) => {
        const of = fileRows(file, first);
        first += file.matches.length;
        return of;
      });
      fill(results, ...rows);
      results.querySelector(".match.picked")?.scrollIntoView({ block: "nearest" });
    }
  }

  async function search(): Promise<void> {
    const mine = ++asked;
    try {
      const next = await events.search({ ...query });
      if (mine !== asked) return;
      found = next;
      problem = null;
    } catch (reason) {
      if (mine !== asked) return;
      found = { files: [], more: false };
      problem = String(reason);
    }
    picked = 0;
    render();
  }

  function soon(): void {
    window.clearTimeout(timer);
    timer = window.setTimeout(() => void search(), SEARCH_AFTER_MS);
  }

  function toggle(option: Option): void {
    query[option] = !query[option];
    render();
    void search();
    input.focus();
  }

  function move(step: number): void {
    const total = matches().length;
    if (total === 0) return;
    picked = (picked + step + total) % total;
    render();
  }

  input.addEventListener("input", () => {
    query.text = input.value;
    soon();
  });
  host.addEventListener("keydown", (event) => {
    // The keys are the search's own while it shows: none reaches the editor or the tree behind it.
    event.stopPropagation();
    const option = event.altKey ? BY_KEY[event.code] : undefined;
    if (option !== undefined) toggle(option);
    else if (event.key === "Escape") close();
    else if (event.key === "ArrowDown") move(1);
    else if (event.key === "ArrowUp") move(-1);
    else if (event.key === "Enter") choose(picked);
    else return;
    event.preventDefault();
  });
  host.addEventListener("mousedown", (event) => {
    if (event.target === host) close();
  });

  return {
    open(text) {
      host.hidden = false;
      if (text !== null && text !== "") {
        query.text = text;
        input.value = text;
      }
      render();
      input.focus();
      input.select();
      // The files may have changed since it was last shown.
      if (query.text !== "") void search();
    },
  };
}
