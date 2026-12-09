// A stand-in for the app's Rust half, for looking at the window in Vite's dev server without the app or the game.
// It is loaded only there (`backend.ts`), and the status bar says it is in use. `?game=off` is the window without
// the game; `?run=threw` makes Run throw, and `?run=slow` runs past its time and returns a while later.

import type { Backend, FilesChanged, GameState, LogLine, Place, Run } from "../backend";

const query = new URLSearchParams(location.search);
const gameOff = query.get("game") === "off";
// `?resources` opens the Resources tab, and `?resources=racing` that script in it.
if (query.has("resources")) {
  const picked = query.get("resources");
  const rows = () => [...document.querySelectorAll<HTMLElement>(".monitor-row")];
  setTimeout(() => document.querySelector<HTMLElement>('button[title^="What each script costs"]')?.click(), 600);
  if (picked) setTimeout(() => rows().find((row) => row.textContent?.includes(picked))?.click(), 1800);
}

const snippets = new Map<string, string>([
  ["heal-player.js", "const ped = natives.getLocalPlayerPed();\nnatives.setEntityHealth(ped, 200, null, false, false);\n"],
  ["probe-water.js", "return natives.getWaterHeight({ x: 0, y: 0, z: 100 });\n"],
  [
    "where-am-i.js",
    [
      "// Where the player is standing, and how they are doing.",
      "const ped = natives.getLocalPlayerPed();",
      "const at = natives.getEntityCoords(ped, true);",
      "const heading = natives.getEntityHeadingRadians(ped);",
      "",
      "console.log(`at ${at.x.toFixed(1)}, ${at.y.toFixed(1)}, ${at.z.toFixed(1)}`);",
      "",
      "await wait(500);",
      "const health = natives.getEntityHealth(ped);",
      "",
      "return { at, heading, health };",
      "",
    ].join("\n"),
  ],
]);

const declarations = `
type Vector3 = { x: number; y: number; z: number };
declare const __gameType: unique symbol;
/**
 * What tells a value of one of the game's types from a plain string, and from a value of another type. It is there
 * for the editor only: when a script runs, the value is the string a command gave.
 */
type GameType<Name extends string> = { readonly [__gameType]: { readonly [Key in Name]: true } };
/** \`entity\`: 32 hex digits, as a command gave it. \`null\` is one that is all zero. */
type Entity = string & GameType<"entity">;
/** \`ped\`: 32 hex digits, as a command gave it. \`null\` is one that is all zero. Taken wherever \`Entity\` is. */
type Ped = Entity & GameType<"ped">;
declare const natives: {
  /**
   * \`GET_LOCAL_PLAYER_PED\` \`0x6471F11FF69D8A77\`
   *
   * Returns the current local player’s ped handle.
   *
   * @returns a \`ped\`, as a command gave it
   * @confidence 99 of 100 — how sure the name is of what the command does
   */
  getLocalPlayerPed(): Ped | null;
  /**
   * @deprecated Another name for \`getLocalPlayerPed\`, the same command: use that.
   */
  playerPedId(): Ped | null;
  /**
   * \`GET_ENTITY_COORDS\` \`0x6C660BB25792A0F9\`
   *
   * Returns the entity’s world position as a Vector3 value. A failed lookup yields a zero vector.
   *
   * @param entity a \`entity\`, as a command gave it
   * @param reservedFlag true or false
   * @returns a position { x, y, z }
   * @confidence 99 of 100 — how sure the name is of what the command does
   */
  getEntityCoords(entity: Entity | null, reservedFlag: boolean): Vector3;
  /**
   * \`GET_ENTITY_HEADING_RADIANS\` \`0x91D0AAF83DCF226A\`
   *
   * Returns the entity’s heading in radians, or zero if the entity cannot be resolved.
   *
   * @param entity a \`entity\`, as a command gave it
   * @returns a number
   * @confidence 98 of 100 — how sure the name is of what the command does
   */
  getEntityHeadingRadians(entity: Entity | null): number;
  /**
   * \`GET_ENTITY_HEALTH\` \`0x158C3F087DC97878\`
   *
   * Returns the entity’s current health as an integer.
   *
   * @param entity a \`entity\`, as a command gave it
   * @returns a whole number
   * @confidence 98 of 100 — how sure the name is of what the command does
   */
  getEntityHealth(entity: Entity | null): number;
  /**
   * \`SET_ENTITY_HEALTH\` \`0x742054EA53D89812\`
   *
   * Sets the entity's health, using the source entity and damage options when applicable.
   *
   * @param entity a \`entity\`, as a command gave it
   * @param health a whole number
   * @param sourceEntity a \`entity\`, as a command gave it
   * @param damageOptionA true or false
   * @param damageOptionB true or false
   * @confidence 99 of 100 — how sure the name is of what the command does
   */
  setEntityHealth(entity: Entity | null, health: number, sourceEntity: Entity | null, damageOptionA: boolean, damageOptionB: boolean): void;
  /**
   * \`SET_CLOCK_TIME\` \`0x04D21127C5AD3A60\`
   *
   * Sets the game clock time. notify controls whether the handler first emits a clock-change notification.
   *
   * @param hour a whole number
   * @param minute a whole number
   * @param second a whole number
   * @param notify true or false
   * @confidence 98 of 100 — how sure the name is of what the command does
   */
  setClockTime(hour: number, minute: number, second: number, notify: boolean): void;
  /**
   * \`GET_WATER_HEIGHT\` \`0xD77EC09603574DC0\`
   *
   * Queries the water surface height into the output float and returns whether the surface passes the visibility check.
   *
   * @param position a position { x, y, z }
   * @returns true or false, then what each reference holds after the call
   * @confidence 98 of 100 — how sure the name is of what the command does
   */
  getWaterHeight(position: Vector3): [boolean, number];
};
declare function wait(ms: number): Promise<void>;
declare const console: { log(...values: unknown[]): void };
`;

const lines: LogLine[] = [
  { number: 1, level: "info", source: "vi_scripthook", text: "scripthook loaded" },
  { number: 2, level: "info", source: "script", text: "selftest: waiting for the world" },
  { number: 3, level: "info", source: "script", text: "selftest: 25 passed, 0 failed" },
];
let frame = 48211;
const print = (level: LogLine["level"], text: string) =>
  lines.push({ number: lines.length + 1, level, source: "script", text });
if (!gameOff) {
  setInterval(() => print("info", "position -261.4 1469.0 4.1"), 1000);
  setTimeout(() => print("warn", "position: the player handle changed, asking again"), 2500);
}

const pause = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
/** Whether the one run the Resources tab shows as lasting has been stopped. */
let stoppedRun = false;
const scripts = new Map<string, string>([
  ["broken.js", "return 1; // a script is a module: this does not load\n"],
  ["position.js", "while (true) {\n  console.log('position', natives.getEntityCoords(natives.getLocalPlayerPed(), true));\n  await wait(1000);\n}\n"],
  ["selftest.js", "console.log('selftest: 25 passed, 0 failed');\n"],
  ["racing/main.js", 'import { laps } from "./track/layout.js";\n\nexport function lap(n) {\n  return n % laps;\n}\n'],
  ["racing/track/layout.js", "export const laps = 3;\n"],
  ["hud/main.js", 'import { lap } from "script:racing";\n\nconsole.log(`lap ${lap(4)}`);\n'],
  ["drift/notes.js", "// Not a script: this folder has no main.js.\n"],
]);
/** A second folder of scripts, as a cloned repository: the game takes `noclip` and `hud` from it, not `weather.js`. */
const more = new Map<string, string>([
  ["noclip/main.js", "export function toggle() {\n  return 'noclip on';\n}\n"],
  ["menu/main.js", 'ui.loadFont("fonts/Mono-Regular.ttf");\nconst menu = ui.load("menu.rml");\n'],
  ["menu/menu.rml", '<rml>\n<head>\n\t<link type="text/rcss" href="menu.rcss"/>\n</head>\n<body>\n\t<div id="title">vi menu</div>\n</body>\n</rml>\n'],
  ["menu/menu.rcss", 'body {\n\tfont-family: "JetBrains Mono";\n\tcolor: #f1f2f5;\n}\n#title { font-size: 26dp; }\n'],
  ["menu/fonts/OFL.txt", "SIL Open Font License, Version 1.1\n"],
  ["hud/main.js", "// The first folder has a hud too: that one is loaded.\n"],
  ["weather.js", "// Not among the folder's `only`: the game leaves it.\n"],
]);
const MORE_DIR = "E:\\gta6\\projects\\vi-scripts";
const files: Record<Place, Map<string, string>> = { snippets, scripts, "scripts.1": more };
/** Files that are not text, by place and name: how many bytes each is. */
const sizes = new Map<string, number>([["scripts.1/menu/fonts/Mono-Regular.ttf", 270_224]]);
const sizedIn = (place: Place) =>
  [...sizes.keys()].filter((path) => path.startsWith(`${place}/`)).map((path) => path.slice(place.length + 1));
/** Folders with no file in them. */
const emptyFolders: Record<Place, Set<string>> = {
  snippets: new Set(),
  scripts: new Set(["racing/audio"]),
  "scripts.1": new Set(),
};
const off = new Set(["position.js"]);
/** As the game would: the files at the top and the folders with a main.js, but those turned off and one that does
 * not parse. */
const loaded = () =>
  [...scripts.keys()]
    .filter((name) => !name.includes("/") || /^[^/]+\/main\.js$/.test(name))
    .map((name) => name.replace(/\/main\.js$/, ""))
    .filter((name) => name !== "broken.js" && !off.has(name))
    .concat(off.has("noclip") ? [] : ["noclip"])
    .sort();
/** Every folder of `place`: those of its files, and the empty ones. */
const foldersOf = (place: Place) => {
  const found = new Set(emptyFolders[place]);
  for (const name of files[place].keys()) {
    const parts = name.split("/").slice(0, -1);
    parts.forEach((_, at) => found.add(parts.slice(0, at + 1).join("/")));
  }
  for (const folder of [...found]) {
    const parts = folder.split("/");
    parts.forEach((_, at) => found.add(parts.slice(0, at + 1).join("/")));
  }
  return [...found].sort();
};
const moveFolder = <T>(map: Map<string, T>, from: string, to: string) => {
  for (const [name, value] of [...map]) {
    if (!name.startsWith(`${from}/`)) continue;
    map.delete(name);
    map.set(to + name.slice(from.length), value);
  }
};

export const fixture: Backend = {
  async gameState(): Promise<GameState> {
    if (gameOff) return { state: "absent" };
    frame += 60;
    return {
      state: "present",
      version: "0.1.0",
      build: "1.0.2.1",
      frame,
      ticking: true,
      scripts: loaded(),
      scripts_dir: "E:\\gta6\\Larp\\mods\\scripts",
      off_dir: "E:\\gta6\\Larp\\mods",
      folders: [
        { dir: "E:\\gta6\\Larp\\mods\\scripts", only: null },
        { dir: MORE_DIR, only: ["noclip", "hud"] },
      ],
    };
  },
  async monitor(seconds, detail) {
    if (gameOff) return null;
    // Made-up costs that move a little, with one slow frame in the stretch.
    const wobble = (base: number, at: number) => base * (0.85 + 0.3 * Math.abs(Math.sin(at * 12.9898 + frame)));
    const history = (base: number, slowAt: number | null) =>
      Array.from({ length: 30 }, (_, at) => (at === slowAt ? base * 5 : wobble(base, at)));
    const row = (name: string, base: number, commands: number, ticks: number, slowAt: number | null = null, memory = 2_400_000) => ({
      name,
      title: name,
      run: null as number | null,
      per_frame_ms: wobble(base, 0),
      slowest_ms: slowAt === null ? base * 1.2 : base * 5,
      slowest_ago_s: seconds * 0.63,
      commands,
      timers: { waits: 1, timeouts: 0, intervals: 1, ticks },
      memory,
      memory_grew: memory > 50_000_000 ? 310_000 * seconds : 0,
      history: history(base, slowAt),
      stopped_ago_s: null,
    });
    const run = { ...row("<run 12>", 0.12, 3, 1), title: "where-am-i.js", run: 12 };
    const scripts = [row("racing", 2.94, 212, 2, 11, 56_300_000), row("hud", 0.86, 148, 1, null, 3_400_000), ...(stoppedRun ? [] : [run]), row("selftest.js", 0.02, 0.4, 0)];
    const all = scripts.reduce((sum, script) => sum + script.per_frame_ms, 0);
    const commands = [
      { name: "getEntityCoords", calls: 96, ms: 1.12 },
      { name: "getEntitySpeed", calls: 48, ms: 0.52 },
      { name: "isControlPressed", calls: 40, ms: 0.31 },
    ];
    return {
      frames: seconds * 60,
      frame_ms: 16.7,
      per_frame_ms: all,
      slowest_ms: 15.8,
      commands: 360.4,
      budget_ms: 200,
      memory: 56_300_000 + 3_400_000 + 2_400_000 * 2,
      memory_limit: 64 << 20,
      chart: Array.from({ length: 60 }, (_, at) => (at === 22 ? 15.8 : wobble(all, at))),
      scripts,
      detail: detail === null ? null : { name: detail, in_commands_ms: detail === "racing" ? 1.95 : 0.4, commands },
    };
  },
  async stopRun(run) {
    const was = !stoppedRun && run === 12;
    stoppedRun = true;
    return was;
  },
  async runs() {
    return gameOff || stoppedRun ? [] : [{ id: 12, name: "where-am-i.js" }];
  },
  async log(after) {
    if (gameOff) return null;
    return { lines: lines.filter((line) => line.number > after), lost: false, last: lines.length };
  },
  async run(): Promise<Run> {
    if (gameOff) {
      return { outcome: "no_game", run: null, text: "the game is not running, or the scripthook is not loaded in it", line: null, ms: 0 };
    }
    print("info", "at -261.4, 1469.0, 4.1");
    await pause(531);
    if (query.get("run") === "threw") {
      return { outcome: "threw", run: null, text: "ReferenceError: pedd is not defined\n    at anonymous line 9", line: 9, ms: 516 };
    }
    if (query.get("run") === "slow") {
      slowUntil = Date.now() + 3000;
      return { outcome: "running", run: 12, text: "", line: null, ms: 10_000 };
    }
    const value = { at: { x: -261.396240234375, y: 1469.039794921875, z: 4.138449668884277 }, heading: 4.110237121582031, health: 171 };
    return { outcome: "returned", run: null, text: JSON.stringify(value, null, 2), line: null, ms: 531 };
  },
  async runResult(run) {
    if (run !== 12 || slowUntil === 0) {
      return { outcome: "failed", run: null, text: `there is no result of run ${run} to tell`, line: null, ms: 0 };
    }
    if (Date.now() < slowUntil) return { outcome: "running", run, text: "", line: null, ms: 0 };
    slowUntil = 0;
    return { outcome: "returned", run: null, text: '"the player is now cs_vicki"', line: null, ms: 0 };
  },
  async reload() {
    return loaded();
  },
  async places() {
    const mods = gameOff ? null : "E:\\gta6\\Larp\\mods\\";
    return [
      { place: "snippets", dir: mods && `${mods}snippets`, only: null },
      { place: "scripts", dir: mods && `${mods}scripts`, only: null },
      { place: "scripts.1", dir: mods && MORE_DIR, only: ["noclip", "hud"] },
    ];
  },
  async folder(place) {
    const dir = place === "scripts.1" ? MORE_DIR : `E:\\gta6\\Larp\\mods\\${place}`;
    const names = [...files[place].keys(), ...sizedIn(place)].sort();
    return { dir, names, folders: foldersOf(place), off: place === "snippets" ? [] : [...off] };
  },
  async createFolder(place, folder) {
    if (foldersOf(place).includes(folder)) throw new Error(`there is a ${folder} already`);
    emptyFolders[place].add(folder);
  },
  async renameFolder(place, from, to) {
    moveFolder(files[place], from, to);
    for (const folder of [...emptyFolders[place]]) {
      if (folder !== from && !folder.startsWith(`${from}/`)) continue;
      emptyFolders[place].delete(folder);
      emptyFolders[place].add(to + folder.slice(from.length));
    }
  },
  async deleteFolder(place, folder) {
    const gone = [...files[place].keys()].filter((name) => name.startsWith(`${folder}/`));
    for (const name of gone) files[place].delete(name);
    for (const empty of [...emptyFolders[place]]) if (empty === folder || empty.startsWith(`${folder}/`)) emptyFolders[place].delete(empty);
    return gone.length;
  },
  async turn(name, on) {
    if (on) off.delete(name);
    else off.add(name);
    return gameOff ? null : loaded();
  },
  async reloadScript() {
    return loaded();
  },
  async read(place, name) {
    if (sizes.has(`${place}/${name}`)) throw new Error(`${name} is not a text file`);
    return files[place].get(name) ?? "";
  },
  async content(place, name) {
    const bytes = sizes.get(`${place}/${name}`);
    return bytes === undefined ? { text: files[place].get(name) ?? "" } : { bytes };
  },
  async reveal() {},
  async search(query) {
    if (query.text === "") return { files: [], more: false };
    // The stand-in looks for the text as it is, letter by letter: the options are the Rust half's to honour.
    const sought = query.case ? query.text : query.text.toLowerCase();
    const found = (Object.keys(files) as Place[]).flatMap((place) =>
      [...files[place]].flatMap(([name, text]) => {
        const matches = text.split("\n").flatMap((line, at) => {
          const from = (query.case ? line : line.toLowerCase()).indexOf(sought);
          if (from < 0) return [];
          const to = from + sought.length;
          const [before, hit, after] = [line.slice(0, from).trimStart(), line.slice(from, to), line.slice(to)];
          return [{ line: at + 1, column: from + 1, length: sought.length, before, found: hit, after }];
        });
        return matches.length > 0 ? [{ place, name, matches }] : [];
      }),
    );
    return { files: found, more: false };
  },
  async write(place, name, content) {
    files[place].set(name, content);
    told(place, [name]);
  },
  async create(place, name) {
    if (files[place].has(name)) throw new Error(`there is a ${name} already`);
    files[place].set(name, "");
    told(place, [name]);
  },
  async rename(place, from, to) {
    if (files[place].has(to)) throw new Error(`there is a ${to} already`);
    files[place].set(to, files[place].get(from) ?? "");
    files[place].delete(from);
    told(place, [from, to]);
  },
  async remove(place, name) {
    files[place].delete(name);
    told(place, [name]);
  },
  async install(name, replace) {
    if (scripts.has(name) && !replace) return { installed: "exists" };
    scripts.set(name, snippets.get(name) ?? "");
    return { installed: "done", loaded: true, scripts: loaded() };
  },
  async declarations() {
    return declarations;
  },
  async setTitle(title) {
    document.title = title;
  },
  // A browser tab has a frame of its own: the buttons of the title bar do nothing here.
  async minimize() {},
  async toggleMaximize() {},
  async isMaximized() {
    return false;
  },
  async close() {},
  onResized() {},
  onFilesChanged(changed) {
    filesChanged = changed;
  },
};

let filesChanged: (change: FilesChanged) => void = () => {};
/** When the slow run of `?run=slow` comes to its value. */
let slowUntil = 0;
/** As the app's watch does: what the window wrote itself is told too, a while after (`watch.rs`). */
const told = (place: Place, names: string[]) => setTimeout(() => filesChanged({ place, names }), 250);

/** Changes made as another editor would, from the browser's console: `viDisk.write("snippets", "a.js", "1")`. */
Object.assign(window, {
  viDisk: {
    write(place: Place, name: string, text: string) {
      files[place].set(name, text);
      filesChanged({ place, names: [name] });
    },
    remove(place: Place, name: string) {
      files[place].delete(name);
      filesChanged({ place, names: [name] });
    },
  },
});
