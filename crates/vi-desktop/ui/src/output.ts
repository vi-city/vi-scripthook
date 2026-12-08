import type { LogLine, Outcome, Run } from "./backend";
import { fill, h, icon, must } from "./dom";

export type Mark = "run" | "ok" | "bad" | "wait";

/** How a run's line in the console reads: its mark, and what follows the name. */
const OUTCOMES: Record<Outcome, (run: Run) => [Mark, string]> = {
  returned: (run) => ["ok", `returned · ${run.ms} ms`],
  threw: (run) => ["bad", `threw · ${run.ms} ms`],
  rejected: () => ["bad", "does not compile"],
  running: (run) => ["wait", `still running after ${run.ms} ms: it goes on in the game, and what it comes to shows here`],
  stopped: () => ["wait", "stopped by a reload"],
  not_ticking: (run) => ["wait", `not started: ${run.text}`],
  no_game: (run) => ["bad", `not started: ${run.text}`],
  failed: (run) => ["bad", `not started: ${run.text}`],
};

const glyphOf = (kind: Mark) => (kind === "run" ? "play" : kind === "ok" ? "check" : kind === "bad" ? "x" : "loader");

/** A value longer than this many lines shows its first ones, and the rest when asked for. */
const SHORT_LINES = 12;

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

/** What a run came to, under its line: its value, or what it threw. Long, it shows its first lines and a button. */
function outcomeValue(run: Run, firstLine: number, reveal: (line: number) => void): HTMLElement | null {
  const failed = run.outcome === "threw" || run.outcome === "rejected";
  if ((run.outcome !== "returned" && !failed) || run.text === "") return null;
  const pre = failed ? thrown(run.text, firstLine, reveal) : coloured(run.text);
  const value = h("div", { class: failed ? "value thrown" : "value" }, pre);
  const lines = run.text.split("\n").length;
  if (lines > SHORT_LINES) {
    value.classList.add("short");
    const all = h("button", { class: "show-all" }, `Show all (${lines} lines)`);
    all.addEventListener("click", () => {
      value.classList.remove("short");
      all.remove();
    });
    value.append(all);
  }
  return value;
}

export interface Console {
  append(lines: LogLine[]): void;
  mark(kind: Mark, text: string): void;
  /** What the run of `name` came to, with its value or error under it. `firstLine` is where in the file it starts. */
  result(name: string, run: Run, firstLine: number): void;
  /** What to say while there are no lines, and whether that is because the game is not there. */
  setEmpty(text: string, gameAbsent: boolean): void;
}

const MOST_ROWS = 5000;
const SCRIPT_SOURCE = "script";

export function createConsole(reveal: (line: number) => void): Console {
  const pane = must<HTMLElement>("#console");
  const body = h("div", { class: "pane-body" });
  const empty = h("div", { class: "empty" });
  let scriptsOnly = true;
  let count = 0;
  let emptyText = "";
  let gameAbsent = false;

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
      if (gameAbsent) {
        fill(
          empty,
          icon("unplug", 22),
          h("div", { class: "title" }, "The game is not running"),
          h("div", { class: "body" }, "Start the game. Run and Reload work once the scripthook is loaded into it. Snippets can be edited meanwhile."),
          h("div", { class: "waiting" }, icon("loader", 12), "Looking for it every second"),
        );
      } else fill(empty, h("div", { class: "body" }, emptyText));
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
  const row = (classes: string, level: Node | string, text: string) =>
    h(
      "div",
      { class: `log ${classes}` },
      h("span", { class: "time" }, now()),
      h("span", { class: "level" }, level),
      h("span", { class: "text" }, text),
    );

  refresh();
  return {
    append(lines) {
      for (const line of lines) {
        const other = line.source === SCRIPT_SOURCE ? "" : " other";
        const text = other ? `${line.source}: ${line.text}` : line.text;
        add(row(`${line.level}${other}`, line.level, text));
      }
      if (lines.length > 0) refresh();
    },
    mark(kind, text) {
      add(row(`mark ${kind}`, icon(glyphOf(kind), 12), text));
      refresh();
    },
    result(name, run, firstLine) {
      const [kind, said] = OUTCOMES[run.outcome](run);
      const line = row(`mark ${kind} result`, icon(glyphOf(kind), 12), `${name} ${said}`);
      if (run.text !== "") {
        line.append(
          h(
            "button",
            { class: "icon-button copy", title: "Copy", onclick: () => void navigator.clipboard.writeText(run.text) },
            icon("copy", 13),
          ),
        );
      }
      const value = outcomeValue(run, firstLine, reveal);
      if (value) line.append(value);
      add(line);
      refresh();
    },
    setEmpty(text, absent) {
      emptyText = text;
      gameAbsent = absent;
      refresh();
    },
  };
}
