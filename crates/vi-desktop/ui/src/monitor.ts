// The Resources tab: what each script costs the game, drawn from what `resources.rs` worked out.

import "./monitor.css";

import type { CostDetail, CostRow, Monitor, Timers } from "./backend";
import { fill, h, icon } from "./dom";

export const STRETCHES = [1, 10, 60] as const;
export type Stretch = (typeof STRETCHES)[number];

export type MonitorView = {
  /** Whether there is a game to measure: not there, there but running no scripts now, or running them. */
  game: "absent" | "waiting" | "running";
  /** What was last known, `null` before the game has answered. */
  data: Monitor | null;
  paused: boolean;
  seconds: Stretch;
  selected: string | null;
};

export interface MonitorEvents {
  select(name: string | null): void;
  setStretch(seconds: Stretch): void;
  setPaused(paused: boolean): void;
  reloadScript(name: string): void;
  turnOff(name: string): void;
  /** Stops code run on request, by its number; `title` is what it is shown as. */
  stopRun(run: number, title: string): void;
}

export interface MonitorPane {
  render(view: MonitorView): void;
  /** What stands beside the tabs while the tab is in front. */
  actions(view: MonitorView): HTMLElement[];
}

/** A row's history is drawn to this many times the costliest script's average: what is above is cut and marked. */
const HISTORY_HEADROOM = 2;
const CHART_PX = 64;
const HISTORY_PX = 18;

const ms = (value: number) => (value >= 100 ? value.toFixed(0) : value >= 10 ? value.toFixed(1) : value.toFixed(2));
const count = (value: number) =>
  value > 0 && value < 1 ? "<1" : Math.round(value).toLocaleString("en-US").replace(/,/g, " ");
/** A length of time with its unit: in microseconds below a hundredth of a millisecond, which would read as none. */
const time = (value: number) => {
  if (value <= 0 || value >= 0.01) return `${ms(value)} ms`;
  const micros = value * 1000;
  return `${micros.toFixed(micros < 1 ? 1 : 0)} µs`;
};
/**
 * How often, from how often in a frame: by the frame when that is once or more, by the second when it is rarer. An
 * interval of 100 ms calls a command a tenth of a time in a frame, which says little; ten times a second says it.
 */
const often = (perFrame: number, frameMs: number) => {
  if (perFrame <= 0 || perFrame >= 1 || frameMs <= 0) return `${count(perFrame)} /frame`;
  const perSecond = (perFrame * 1000) / frameMs;
  return perSecond < 0.1 ? "<0.1 /s" : `${perSecond.toFixed(perSecond < 10 ? 1 : 0)} /s`;
};
const ago = (seconds: number) => (seconds < 10 ? `${seconds.toFixed(1)} s ago` : `${Math.round(seconds)} s ago`);
const share = (part: number, whole: number) => {
  if (whole <= 0 || part <= 0) return "0%";
  const percent = (part / whole) * 100;
  return percent < 1 ? "<1%" : `${Math.round(percent)}%`;
};
const timersOf = (timers: Timers) => timers.waits + timers.timeouts + timers.intervals + timers.ticks;
/** A count of bytes: in megabytes, and in kilobytes below one. */
const bytes = (value: number) => (value >= 1 << 20 ? `${(value / (1 << 20)).toFixed(1)} MB` : `${Math.round(value / 1024)} KB`);
/** An engine that holds this much of what it may is near where what it allocates throws. */
const NEARLY_FULL = 0.8;
const nearlyFull = (row: CostRow, data: Monitor) => data.memory_limit > 0 && row.memory >= data.memory_limit * NEARLY_FULL;
const SHARED = "The engine all code run on request shares holds this";
/** A run of code on request, a script that is one file, or one that is a folder. */
const glyph = (row: CostRow) => (row.run !== null ? "play" : row.name.endsWith(".js") ? "file" : "script");

export function createMonitor(host: HTMLElement, events: MonitorEvents): MonitorPane {
  function empty(glyph: "unplug" | "hourglass" | "activity" | "loader", title: string, body: string): HTMLElement {
    return h(
      "div",
      { class: "empty" },
      icon(glyph, 22),
      h("div", { class: "title" }, title),
      h("div", { class: "body" }, body),
    );
  }

  /** Bars of `values`, the tallest at `top`; `tone` says which are marked, and how. */
  function bars(values: number[], top: number, px: number, tone: (value: number) => string): HTMLElement {
    const box = h("div", { class: "bars" });
    box.style.height = `${px}px`;
    for (const value of values) {
      const bar = h("span", { class: value > 0 ? `bar ${tone(value)}` : "bar none" });
      bar.style.height = `${value > 0 ? Math.max(1, Math.round((Math.min(value, top) / top) * px)) : 1}px`;
      box.append(bar);
    }
    return box;
  }

  function summary(view: MonitorView, data: Monitor): HTMLElement {
    const timers = data.scripts.reduce((sum, row) => sum + timersOf(row.timers), 0);
    const stopped = data.budget_ms * 0.95;
    const tone = (value: number) => (value >= stopped ? "stopped" : value > data.frame_ms / 2 ? "slow" : "");
    const total = (label: string, value: string, slow = false, title = "") =>
      h("div", { class: "total-row", title }, h("span", {}, label), h("span", { class: slow ? "value slow" : "value" }, value));
    const measured = data.frames > 0;
    return h(
      "div",
      { class: view.paused ? "monitor-summary paused" : "monitor-summary" },
      h(
        "div",
        { class: "total" },
        h(
          "div",
          { class: "total-head" },
          h("span", { class: "section-title" }, "SCRIPTS, EACH FRAME"),
          view.paused && h("span", { class: "chip" }, "PAUSED"),
        ),
        h("div", { class: "total-value" }, h("span", { class: "number" }, ms(data.per_frame_ms)), h("span", { class: "unit" }, "ms")),
        h(
          "div",
          { class: "total-share" },
          measured ? `${share(data.per_frame_ms, data.frame_ms)} of a ${ms(data.frame_ms)} ms frame` : "No frame measured yet",
        ),
      ),
      h(
        "div",
        { class: "chart" },
        h("div", { class: "chart-top" }, measured ? `${ms(data.frame_ms)} ms, a whole frame` : "a whole frame"),
        bars(data.chart, Math.max(data.frame_ms, 0.001), CHART_PX, tone),
        h("div", { class: "chart-axis" }, h("span", {}, `${view.seconds} s before`), h("span", {}, view.paused ? "paused" : "now")),
      ),
      h(
        "div",
        { class: "totals" },
        total("Slowest frame", measured ? `${ms(data.slowest_ms)} ms` : "—", tone(data.slowest_ms) !== ""),
        total("Commands", often(data.commands, data.frame_ms)),
        total("Timers", count(timers)),
        total("Memory", bytes(data.memory), false, "What the engines of all the scripts hold, and the one that runs code on request"),
        total("Frames a second", measured && data.frame_ms > 0 ? count(1000 / data.frame_ms) : "—"),
      ),
    );
  }

  function rowOf(row: CostRow, data: Monitor, view: MonitorView, top: number): HTMLElement {
    const selected = view.selected === row.name;
    const slow = row.slowest_ms > data.frame_ms / 2;
    const stopped = row.stopped_ago_s !== null;
    const cell = (text: string, tone = "", title = "") => h("span", { class: `cell number ${tone}`, title }, text);
    const part = data.frame_ms > 0 ? Math.min(1, row.per_frame_ms / data.frame_ms) : 0;
    const track = h("span", { class: "track" }, h("span", { class: "part" }));
    (track.firstChild as HTMLElement).style.width = `${Math.max(row.per_frame_ms > 0 ? 2 : 0, part * 100)}%`;
    const element = h(
      "div",
      {
        class: `monitor-row${selected ? " selected" : ""}${stopped ? " stopped" : ""}`,
        onclick: () => events.select(selected ? null : row.name),
      },
      h(
        "span",
        { class: "cell script" },
        icon(glyph(row), 14),
        h("span", { class: "name" }, row.title),
        row.run !== null && h("span", { class: "tag", title: "Code run on request: it lasts while it has a timer" }, `run ${row.run}`),
        stopped && h("span", { class: "state" }, `stopped at ${ms(data.budget_ms)} ms, ${ago(row.stopped_ago_s ?? 0)}`),
      ),
      h("span", { class: "cell history" }, bars(row.history, top, HISTORY_PX, (value) => (value > top ? "slow" : ""))),
      cell(time(row.per_frame_ms), "main"),
      cell(time(row.slowest_ms), stopped ? "stopped" : slow ? "slow" : ""),
      h("span", { class: "cell share" }, track, h("span", {}, share(row.per_frame_ms, data.frame_ms))),
      cell(often(row.commands, data.frame_ms), "wide"),
      cell(count(timersOf(row.timers))),
      cell(bytes(row.memory), nearlyFull(row, data) ? "slow" : "", row.run !== null ? SHARED : ""),
    );
    element.setAttribute("role", "button");
    return element;
  }

  function table(view: MonitorView, data: Monitor): HTMLElement[] {
    const column = (label: string, kind: string, sorted = false) =>
      h("span", { class: `cell ${kind}${sorted ? " sorted" : ""}` }, sorted && icon("arrowDown", 10), label);
    const head = h(
      "div",
      { class: "monitor-head" },
      column("SCRIPT", "script"),
      column(`LAST ${view.seconds} S`, "history"),
      column("PER FRAME", "number", true),
      column("SLOWEST", "number"),
      column("OF A FRAME", "share"),
      column("COMMANDS", "number wide"),
      column("TIMERS", "number"),
      column("MEMORY", "number"),
    );
    const costliest = data.scripts.reduce((most, row) => Math.max(most, row.per_frame_ms), 0);
    const top = Math.max(costliest * HISTORY_HEADROOM, 0.05);
    const rows =
      data.scripts.length > 0
        ? h("div", { class: "monitor-rows" }, ...data.scripts.map((row) => rowOf(row, data, view, top)))
        : h(
            "div",
            { class: "monitor-rows" },
            empty(
              "activity",
              "No script is running",
              "A script in the scripts folder, or a snippet that still has a timer after its run, appears here with what it costs.",
            ),
          );
    const note = view.paused
      ? h("div", { class: "monitor-note paused" }, icon("pause", 12), "Paused: nothing is measured now. These are the numbers from before.")
      : h("div", { class: "monitor-note" }, icon("info", 12), "Measured only while this tab is open: the measuring costs a little itself.");
    return [head, rows, note];
  }

  function memoryOf(row: CostRow, data: Monitor, seconds: Stretch): (Node | false)[] {
    const full = data.memory_limit > 0 ? Math.min(1, row.memory / data.memory_limit) : 0;
    const gauge = h("div", { class: nearlyFull(row, data) ? "gauge nearly-full" : "gauge" }, h("span", { class: "part" }));
    (gauge.firstChild as HTMLElement).style.width = `${Math.max(1, full * 100)}%`;
    const fact = (label: string, value: string) =>
      h("div", { class: "legend" }, h("span", { class: "label" }, label), h("span", { class: "value" }, value));
    // Below a kilobyte either way it is the engine's own coming and going.
    const grew =
      Math.abs(row.memory_grew) < 1024 ? "no change" : `${row.memory_grew > 0 ? "+" : "−"}${bytes(Math.abs(row.memory_grew))}`;
    return [
      gauge,
      fact("Held now", `${bytes(row.memory)} · ${share(row.memory, data.memory_limit)} of ${bytes(data.memory_limit)}`),
      fact(`Over the last ${seconds} s`, grew),
    ];
  }

  function detailOf(row: CostRow, detail: CostDetail | null, data: Monitor, seconds: Stretch): HTMLElement {
    const section = (title: string, note: string | null, ...children: (Node | false)[]) =>
      h(
        "div",
        { class: "detail-section" },
        h("div", { class: "detail-section-head" }, h("span", { class: "section-title" }, title), note !== null && h("span", { class: "note" }, note)),
        ...children,
      );
    const inCommands = Math.min(detail?.in_commands_ms ?? 0, row.per_frame_ms);
    const split = h("div", { class: "split" }, h("span", { class: "in-commands" }), h("span", { class: "in-script" }));
    (split.firstChild as HTMLElement).style.flexGrow = String(inCommands);
    (split.lastChild as HTMLElement).style.flexGrow = String(Math.max(row.per_frame_ms - inCommands, 0.0001));
    const legend = (kind: string, label: string, value: number) =>
      h(
        "div",
        { class: "legend" },
        h("span", { class: `swatch ${kind}` }),
        h("span", { class: "label" }, label),
        h("span", { class: "value" }, `${time(value)} · ${share(value, row.per_frame_ms)}`),
      );
    const costliest = detail?.commands[0]?.ms ?? 0;
    const commands = (detail?.commands ?? []).map((command) => {
      const track = h("span", { class: "track" }, h("span", { class: "part" }));
      (track.firstChild as HTMLElement).style.width = `${costliest > 0 ? Math.max(4, (command.ms / costliest) * 100) : 0}%`;
      return h(
        "div",
        { class: "command" },
        h("span", { class: "name", title: command.name }, command.name),
        track,
        h("span", { class: "calls" }, often(command.calls, data.frame_ms)),
        h("span", { class: "time" }, time(command.ms)),
      );
    });
    const kinds: [number, string][] = [
      [row.timers.ticks, "setTick"],
      [row.timers.intervals, "setInterval"],
      [row.timers.timeouts, "setTimeout"],
      [row.timers.waits, "wait"],
    ];
    const chips = kinds
      .filter(([number]) => number > 0)
      .map(([number, kind]) => h("span", { class: "chip" }, h("span", { class: "number" }, String(number)), kind));
    const stopped =
      row.stopped_ago_s !== null &&
      h(
        "div",
        { class: "callout stopped" },
        icon("stopped", 14),
        h(
          "div",
          {},
          h("div", { class: "title" }, `Stopped ${ago(row.stopped_ago_s)}`),
          `It ran for ${ms(data.budget_ms)} ms without giving the game its turn, and the game stood still that long. A loop needs await wait(0).`,
        ),
      );
    const slow =
      row.stopped_ago_s === null &&
      row.slowest_ms > data.frame_ms / 2 &&
      h("div", { class: "callout" }, icon("warn", 13), `Its slowest frame took ${ms(row.slowest_ms)} ms, ${ago(row.slowest_ago_s)}.`);
    const full =
      nearlyFull(row, data) &&
      h(
        "div",
        { class: "callout" },
        icon("warn", 13),
        `It holds ${bytes(row.memory)} of the ${bytes(data.memory_limit)} an engine may. Past that, what it allocates throws.`,
      );
    const run = row.run;
    const buttons =
      run !== null
        ? h(
            "div",
            { class: "detail-actions" },
            h(
              "button",
              { class: "action", title: "Its timers go, and nothing of it runs again", onclick: () => events.stopRun(run, row.title) },
              icon("stopped", 13),
              "Stop it",
            ),
          )
        : row.stopped_ago_s !== null &&
          h(
            "div",
            { class: "detail-actions" },
            h("button", { class: "action", onclick: () => events.reloadScript(row.name) }, icon("reload", 13), `Reload ${row.name}`),
            h("button", { class: "action", onclick: () => events.turnOff(row.name) }, icon("power", 13), "Turn off"),
          );
    return h(
      "div",
      { class: "monitor-detail" },
      h(
        "div",
        { class: "detail-head" },
        icon(glyph(row), 15),
        h("span", { class: "name" }, row.title),
        h("button", { class: "icon-button", title: "Close", onclick: () => events.select(null) }, icon("x", 13)),
      ),
      stopped,
      section(`WHERE ITS ${time(row.per_frame_ms).toUpperCase().replace("µS", "µs")} GO`, null, split, legend("in-commands", "In the game's commands", inCommands), legend("in-script", "In the script's own code", Math.max(row.per_frame_ms - inCommands, 0))),
      section(
        "COMMANDS IT CALLS",
        "how often, and their time in a frame",
        commands.length > 0
          ? h("div", { class: "commands" }, ...commands)
          : h("div", { class: "nothing" }, detail === null ? "Asking the game." : "None in this stretch of time."),
      ),
      section(
        "WHAT KEEPS IT RUNNING",
        null,
        chips.length > 0
          ? h("div", { class: "chips" }, ...chips)
          : h("div", { class: "nothing" }, "No timer: it has finished, or it waits to be called."),
      ),
      section("MEMORY", run === null ? "what its engine holds" : "of the engine all code run on request shares", ...memoryOf(row, data, seconds)),
      h("div", { class: "spacer" }),
      slow,
      full,
      buttons,
    );
  }

  function render(view: MonitorView): void {
    if (view.game === "absent") {
      fill(host, empty("unplug", "Nothing to measure", "The game is not running. The numbers start once it runs with the scripthook in it."));
      return;
    }
    if (view.game === "waiting") {
      const body = "It is loading or paused, so there are no frames to measure. The numbers go on when the scripts do.";
      fill(host, empty("hourglass", "The game is not running scripts now", body));
      return;
    }
    const { data } = view;
    if (data === null) {
      fill(host, empty("loader", "Asking the game", "The first numbers come within a second."));
      return;
    }
    // What is drawn is drawn again every time the game is asked: where the lists were scrolled to is kept.
    const scrolled = [".monitor-rows", ".monitor-detail"].map((list) => host.querySelector(list)?.scrollTop ?? 0);
    const row = data.scripts.find((candidate) => candidate.name === view.selected);
    const detail = data.detail?.name === view.selected ? data.detail : null;
    fill(
      host,
      h("div", { class: "monitor-main" }, summary(view, data), ...table(view, data)),
      row !== undefined && detailOf(row, detail, data, view.seconds),
    );
    [".monitor-rows", ".monitor-detail"].forEach((list, at) => {
      const element = host.querySelector(list);
      if (element) element.scrollTop = scrolled[at] ?? 0;
    });
  }

  function actions(view: MonitorView): HTMLElement[] {
    const measuring = view.game === "running";
    const stretches = h(
      "div",
      { class: "segmented" },
      ...STRETCHES.map((seconds) =>
        h(
          "button",
          { class: seconds === view.seconds ? "on" : "", disabled: !measuring, onclick: () => events.setStretch(seconds) },
          `${seconds} s`,
        ),
      ),
    );
    const pause = h(
      "button",
      {
        class: view.paused ? "action resume" : "action",
        title: view.paused ? "Measure again" : "Stop measuring, and keep these numbers",
        disabled: !measuring,
        onclick: () => events.setPaused(!view.paused),
      },
      icon(view.paused ? "play" : "pause", 13),
      view.paused ? "Resume" : "Pause",
    );
    return [h("span", { class: "monitor-over" }, "Averaged over"), stretches, pause];
  }

  return { render, actions };
}
