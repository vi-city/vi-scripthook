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
  /** \`PLAYER_PED_ID\` in PLAYER. Catalog confidence: verified-high. */
  playerPedId(): Entity | null;
  /** \`GET_ENTITY_COORDS\` in ENTITY. Catalog confidence: guide. */
  getEntityCoords(entity: Entity | null, alive: boolean): Vector3;
  /** \`GET_ENTITY_HEADING\` in ENTITY. Catalog confidence: corroborated. */
  getEntityHeading(entity: Entity | null): number;
  /** \`GET_ENTITY_HEALTH\` in ENTITY. Catalog confidence: verified-high. */
  getEntityHealth(entity: Entity | null): number;
  /** \`GET_ENTITY_HEIGHT_ABOVE_GROUND\` in ENTITY. Catalog confidence: verified-medium. */
  getEntityHeightAboveGround(entity: Entity | null, b1: boolean): number;
  /** \`SET_ENTITY_HEALTH\` in ENTITY. Catalog confidence: guide. */
  setEntityHealth(entity: Entity | null, health: number, p2: number): void;
  /** \`GET_WATER_HEIGHT\` in WATER. Catalog confidence: guide. */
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
  ["notes/todo.js", "// Not a script: this folder has no main.js.\n"],
]);
const files: Record<Place, Map<string, string>> = { snippets, scripts };
/** As the game would: the files at the top and the folders with a main.js, but for one that does not parse. */
const loaded = () =>
  [...scripts.keys()]
    .filter((name) => !name.includes("/") || name.endsWith("/main.js"))
    .map((name) => name.replace(/\/main\.js$/, ""))
    .filter((name) => name !== "broken.js")
    .sort();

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
    return { dir: `E:\\gta6\\Larp\\mods\\${place}`, names: [...files[place].keys()].sort() };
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
