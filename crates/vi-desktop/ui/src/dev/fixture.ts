// A stand-in for the app's Rust half, for looking at the window in Vite's dev server without the app or the game.
// It is loaded only there (`backend.ts`), and the status bar says it is in use. `?game=off` is the window without
// the game; `?run=threw` makes Run throw.

import type { Backend, GameState, LogLine, Place, Run } from "../backend";

const query = new URLSearchParams(location.search);
const gameOff = query.get("game") === "off";

const snippets = new Map<string, string>([
  ["heal-player.js", "const ped = natives.playerPedId();\nnatives.setEntityHealth(ped, 200, 0);\n"],
  ["probe-water.js", "return natives.getWaterHeight({ x: 0, y: 0, z: 100 });\n"],
  [
    "where-am-i.js",
    [
      "// Where the player is standing, and how they are doing.",
      "const ped = natives.playerPedId();",
      "const at = natives.getEntityCoords(ped, true);",
      "const heading = natives.getEntityHeading(ped);",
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
type Entity = string;
declare const natives: {
  /**
   * \`PLAYER_PED_ID\` \`0xD80958FC74E988A6\` in PLAYER
   *
   * @returns an entity handle
   * @confidence verified-high — how sure the catalog is of this signature
   */
  playerPedId(): Entity | null;
  /**
   * \`GET_ENTITY_COORDS\` \`0x6C660BB25792A0F9\` in ENTITY
   *
   * @param entity an entity handle
   * @param alive true or false
   * @returns a position { x, y, z }
   * @confidence guide — how sure the catalog is of this signature
   */
  getEntityCoords(entity: Entity | null, alive: boolean): Vector3;
  /**
   * \`GET_ENTITY_HEADING\` \`0x91D0AAF83DCF226A\` in ENTITY
   *
   * @param entity an entity handle
   * @returns a number
   * @confidence corroborated — how sure the catalog is of this signature
   */
  getEntityHeading(entity: Entity | null): number;
  /**
   * \`GET_ENTITY_HEALTH\` \`0x158C3F087DC97878\` in ENTITY
   *
   * @param entity an entity handle
   * @returns a whole number
   * @confidence verified-high — how sure the catalog is of this signature
   */
  getEntityHealth(entity: Entity | null): number;
  /**
   * \`SET_CLOCK_TIME\` \`0x04D21127C5AD3A60\` in CLOCK
   *
   * @param hour a whole number
   * @param minute a whole number
   * @param second a whole number
   * @param notify true or false
   * @confidence verified-high — how sure the catalog is of this signature
   */
  setClockTime(hour: number, minute: number, second: number, notify: boolean): void;
  /** \`GET_WATER_HEIGHT\` in WATER. */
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
const scripts = new Map<string, string>([
  ["broken.js", "return 1; // a script is a module: this does not load\n"],
  ["position.js", "while (true) {\n  console.log('position', natives.getEntityCoords(natives.playerPedId(), true));\n  await wait(1000);\n}\n"],
  ["selftest.js", "console.log('selftest: 25 passed, 0 failed');\n"],
  ["racing/main.js", 'import { laps } from "./track/layout.js";\n\nexport function lap(n) {\n  return n % laps;\n}\n'],
  ["racing/track/layout.js", "export const laps = 3;\n"],
  ["hud/main.js", 'import { lap } from "script:racing";\n\nconsole.log(`lap ${lap(4)}`);\n'],
  ["drift/notes.js", "// Not a script: this folder has no main.js.\n"],
]);
const files: Record<Place, Map<string, string>> = { snippets, scripts };
/** Folders with no file in them. */
const emptyFolders: Record<Place, Set<string>> = { snippets: new Set(), scripts: new Set(["racing/audio"]) };
const off = new Set(["position.js"]);
/** As the game would: the files at the top and the folders with a main.js, but those turned off and one that does
 * not parse. */
const loaded = () =>
  [...scripts.keys()]
    .filter((name) => !name.includes("/") || /^[^/]+\/main\.js$/.test(name))
    .map((name) => name.replace(/\/main\.js$/, ""))
    .filter((name) => name !== "broken.js" && !off.has(name))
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
    };
  },
  async log(after) {
    if (gameOff) return null;
    return { lines: lines.filter((line) => line.number > after), lost: false, last: lines.length };
  },
  async run(): Promise<Run> {
    if (gameOff) {
      return { outcome: "no_game", text: "the game is not running, or the scripthook is not loaded in it", line: null, ms: 0 };
    }
    print("info", "at -261.4, 1469.0, 4.1");
    await pause(531);
    if (query.get("run") === "threw") {
      return { outcome: "threw", text: "ReferenceError: pedd is not defined\n    at anonymous line 9", line: 9, ms: 516 };
    }
    const value = { at: { x: -261.396240234375, y: 1469.039794921875, z: 4.138449668884277 }, heading: 4.110237121582031, health: 171 };
    return { outcome: "returned", text: JSON.stringify(value, null, 2), line: null, ms: 531 };
  },
  async reload() {
    return loaded();
  },
  async folder(place) {
    const dir = `E:\\gta6\\Larp\\mods\\${place}`;
    return { dir, names: [...files[place].keys()].sort(), folders: foldersOf(place), off: place === "scripts" ? [...off] : [] };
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
    return files[place].get(name) ?? "";
  },
  async write(place, name, content) {
    files[place].set(name, content);
  },
  async create(place, name) {
    if (files[place].has(name)) throw new Error(`there is a ${name} already`);
    files[place].set(name, "");
  },
  async rename(place, from, to) {
    if (files[place].has(to)) throw new Error(`there is a ${to} already`);
    files[place].set(to, files[place].get(from) ?? "");
    files[place].delete(from);
  },
  async remove(place, name) {
    files[place].delete(name);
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
};
