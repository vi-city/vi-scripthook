import type { LogLine, Outcome, Run } from "./backend";
import { fill, h, icon, must } from "./dom";

export type ResultView =
  | { kind: "idle" }
  | { kind: "absent" }
  | { kind: "running"; name: string }
  /** `firstLine` is the line of the snippet the code that ran starts on. */
  | { kind: "done"; run: Run; firstLine: number };

type Tone = "ok" | "bad" | "wait";

const OUTCOMES: Record<Outcome, { label: string; tone: Tone; note?: string }> = {
  returned: { label: "Returned", tone: "ok" },
  threw: { label: "Threw", tone: "bad" },
  rejected: { label: "Does not compile", tone: "bad" },
  running: {
    label: "Still running",
    tone: "wait",
    note: "It did not finish in the time given and goes on in the game. What it comes to is written to the log.",
  },
  stopped: { label: "Stopped", tone: "wait", note: "A reload of the scripts stopped it before it finished." },
  not_ticking: { label: "Not started", tone: "wait" },
  no_game: { label: "Not started", tone: "bad" },
  failed: { label: "Link failed", tone: "bad" },
};

const JSON_PART = /("(?:[^"\\]|\\.)*")(\s*:)?|(-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?)|\b(true|false|null|undefined)\b|([{}[\],])/g;

/** A value as the engine shows it (JSON, with what JSON has no word for), in colors. */
function coloured(value: string): HTMLElement {
  const pre = h("pre");
  let at = 0;
  for (const part of value.matchAll(JSON_PART)) {
    pre.append(value.slice(at, part.index));
    at = part.index + part[0].length;
    const [, text, colon, number, word, punct] = part;
    if (text !== undefined) {
      pre.append(h("span", { class: colon ? "key" : "string" }, text));
      if (colon) pre.append(h("span", { class: "punct" }, colon));
    } else if (number !== undefined) pre.append(h("span", { class: "number" }, number));
    else if (word !== undefined) pre.append(h("span", { class: "word" }, word));
    else if (punct !== undefined) pre.append(h("span", { class: "punct" }, punct));
  }
  pre.append(value.slice(at));
  return pre;
}

/** An error and its frames. A frame the backend gave a line (`at f line 3`) leads to that line. */
function thrown(text: string, firstLine: number, reveal: (line: number) => void): HTMLElement {
  const [message, ...frames] = text.split("\n");
  const pre = h("pre", {}, h("span", { class: "error-message" }, message ?? ""));
  for (const frame of frames) {
    const line = /^(.*)line (\d+)$/.exec(frame);
    if (!line) {
      pre.append("\n", h("span", { class: "frame" }, frame));
      continue;
    }
    const inSnippet = firstLine + Number(line[2]) - 1;
    const link = h("button", { onclick: () => reveal(inSnippet) }, `line ${inSnippet}`);
    pre.append("\n", h("span", { class: "frame" }, line[1] ?? "", link));
  }
  return pre;
}

export function createResult(reveal: (line: number) => void): (view: ResultView) => void {
  const pane = must<HTMLElement>("#result");
  const head = (...right: (Node | false)[]) => {
    const [status, ...rest] = right;
    return h(
      "div",
      { class: "pane-head" },
      h("div", { class: "left" }, h("span", { class: "section-title" }, "RESULT"), status),
      h("div", { class: "right" }, ...rest),
    );
  };
  const empty = (...children: (Node | string)[]) => h("div", { class: "pane-body" }, h("div", { class: "empty" }, ...children));

  return (view) => {
    if (view.kind === "idle") {
      fill(pane, head(), empty(h("div", { class: "body" }, "Nothing has run yet. Ctrl+Enter runs the snippet, or what is selected of it.")));
      return;
    }
    if (view.kind === "absent") {
      fill(
        pane,
        head(),
        empty(
          icon("unplug", 22),
          h("div", { class: "title" }, "The game is not running"),
          h("div", { class: "body" }, "Start the game. Run and Reload work once the scripthook is loaded into it. Snippets can be edited meanwhile."),
          h("div", { class: "waiting" }, icon("loader", 12), "Looking for it every second"),
        ),
      );
      return;
    }
    if (view.kind === "running") {
      const status = h("span", { class: "outcome wait" }, icon("loader", 13), "Running");
      fill(pane, head(status), empty(h("div", { class: "body" }, `${view.name} is running in the game.`)));
      return;
    }
    const { run, firstLine } = view;
    const outcome = OUTCOMES[run.outcome];
    const status = h("span", { class: `outcome ${outcome.tone}` }, icon(outcome.tone === "ok" ? "check" : outcome.tone === "bad" ? "x" : "loader", 13), outcome.label);
    const copy = h(
      "button",
      { class: "icon-button", title: "Copy", disabled: run.text === "", onclick: () => void navigator.clipboard.writeText(run.text) },
      icon("copy", 13),
    );
    const body = h("div", { class: "pane-body" });
    if (run.outcome === "returned") body.append(coloured(run.text));
    else if (run.outcome === "threw" || run.outcome === "rejected") {
      body.append(thrown(run.text, firstLine, reveal));
      if (run.line !== null) body.append(h("div", { class: "note" }, "The line is marked in the editor."));
    } else body.append(h("div", { class: "note" }, outcome.note ?? run.text));
    fill(pane, head(status, h("span", { class: "duration" }, `${run.ms} ms`), copy), body);
  };
}

export type Mark = "run" | "ok" | "bad" | "wait";

export interface Console {
  /** `dated` is false for lines that were written before the app saw them: when is not known. */
  append(lines: LogLine[], dated: boolean): void;
  mark(kind: Mark, text: string): void;
  /** What to say while there are no lines. */
  setEmpty(text: string): void;
}

const MOST_ROWS = 5000;
const SCRIPT_SOURCE = "script";

export function createConsole(): Console {
  const pane = must<HTMLElement>("#console");
  const body = h("div", { class: "pane-body" });
  const empty = h("div", { class: "empty" });
  let scriptsOnly = true;
  let count = 0;
  let emptyText = "";

  const filter = (label: string, only: boolean) =>
    h("button", { class: scriptsOnly === only ? "on" : "", onclick: () => setFilter(only) }, label);
  const filters = h("div", { class: "segmented" });
  const clear = h("button", { class: "clear", onclick: () => reset() }, icon("trash", 13), "Clear");
  fill(
    pane,
    h(
      "div",
      { class: "pane-head" },
      h("div", { class: "left" }, h("span", { class: "section-title" }, "CONSOLE"), filters),
      h("div", { class: "right" }, clear),
    ),
    body,
  );

  const rows = () => body.querySelectorAll(scriptsOnly ? ".log:not(.other)" : ".log").length;
  function refresh() {
    fill(filters, filter("Scripts", true), filter("Everything", false));
    pane.classList.toggle("scripts-only", scriptsOnly);
    const none = rows() === 0;
    clear.disabled = body.querySelector(".log") === null;
    if (none) {
      empty.textContent = emptyText;
      body.prepend(empty);
    } else empty.remove();
  }
  function setFilter(only: boolean) {
    scriptsOnly = only;
    refresh();
    body.scrollTop = body.scrollHeight;
  }
  function reset() {
    body.replaceChildren();
    count = 0;
    refresh();
  }
  function add(row: HTMLElement) {
    const atEnd = body.scrollHeight - body.scrollTop - body.clientHeight < 24;
    body.append(row);
    if (++count > MOST_ROWS) {
      body.querySelector(".log")?.remove();
      count--;
    }
    if (atEnd) body.scrollTop = body.scrollHeight;
  }
  const now = () => {
    const time = new Date();
    const two = (part: number) => String(part).padStart(2, "0");
    const millis = String(time.getMilliseconds()).padStart(3, "0");
    return `${two(time.getHours())}:${two(time.getMinutes())}:${two(time.getSeconds())}.${millis}`;
  };
  const row = (classes: string, level: Node | string, text: string, dated = true) =>
    h(
      "div",
      { class: `log ${classes}` },
      h("span", { class: "time" }, dated ? now() : ""),
      h("span", { class: "level" }, level),
      h("span", { class: "text" }, text),
    );

  refresh();
  return {
    append(lines, dated) {
      for (const line of lines) {
        const other = line.source === SCRIPT_SOURCE ? "" : " other";
        const text = other ? `${line.source}: ${line.text}` : line.text;
        add(row(`${line.level}${other}`, line.level, text, dated));
      }
      if (lines.length > 0) refresh();
    },
    mark(kind, text) {
      const glyph = kind === "run" ? "play" : kind === "ok" ? "check" : kind === "bad" ? "x" : "loader";
      add(row(`mark ${kind}`, icon(glyph, 12), text));
      refresh();
    },
    setEmpty(text) {
      emptyText = text;
      refresh();
    },
  };
}
