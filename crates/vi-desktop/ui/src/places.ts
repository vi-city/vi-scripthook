// The folders the app edits, as the tree and the editor need to tell of them: which are of scripts, what each is
// called, and which script of a name two folders have is the one the game loads.

import type { Folder, Place, PlaceInfo } from "./backend";
import { isCode } from "./kinds";

export type Folders = Record<Place, Folder | null>;

export const isScripts = (place: Place) => place !== "snippets";

/** What a place is called in the tree: `snippets`, `scripts`, or its folder's own name for a folder after the first. */
export function titleOf(info: PlaceInfo): string {
  if (info.place === "snippets" || info.place === "scripts") return info.place;
  return info.dir?.split(/[\\/]/).filter(Boolean).pop() ?? info.place;
}

/** The folder a place's own is in, for the tree to tell two folders of one name apart. */
export const whereOf = (info: PlaceInfo) => info.dir?.replace(/[\\/]+[^\\/]+[\\/]*$/, "") ?? "";

/** The scripts of a folder, by name: each `.js` file at its top (`hello.js`), and each folder with a `main.js`. */
export function scriptsOf(folder: Folder | null): string[] {
  const names = folder?.names ?? [];
  return [
    ...names.filter((name) => !name.includes("/") && isCode(name)),
    ...names.filter((name) => /^[^/]+\/main\.js$/.test(name)).map((name) => name.slice(0, name.indexOf("/"))),
  ];
}

/** Whether the game takes the script `name` from the place: its `only`, if it has one, names it. */
export const takes = (info: PlaceInfo, name: string) =>
  info.only === null || info.only.some((wanted) => wanted === name || `${wanted}.js` === name);

/**
 * Why the game does not load the script `name` of `place`, though it is there: its folder's `only` leaves it out, or
 * an earlier folder has a script of its name. `null` for one it does load.
 */
export function leftOut(places: PlaceInfo[], folders: Folders, place: Place, name: string): string | null {
  const at = places.findIndex((info) => info.place === place);
  const own = places[at];
  if (own === undefined) return null;
  if (!takes(own, name)) return "not taken";
  const first = places
    .slice(0, at)
    .find((info) => isScripts(info.place) && takes(info, name) && scriptsOf(folders[info.place] ?? null).includes(name));
  return first ? `${titleOf(first)} has one` : null;
}
