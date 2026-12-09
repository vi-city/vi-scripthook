// Following what other programs do to the open files on disk: an edit shows in the editor, and one that meets what
// is still being typed, or a file deleted, asks what to do.

import type { FilesChanged, Place } from "./backend";
import { h } from "./dom";
import { isCode } from "./kinds";
import type { FileRef } from "./sidebar";

/** How an open file stands with its copy on disk, when they part. */
export type DiskState = "changed" | "deleted";

/** How long a file missing from its folder is waited for before it counts as deleted: a move by the app itself is a
 * removal and a new file, which the tab follows meanwhile. */
const DELETED_AFTER_MS = 500;
/** How many of the app's own last writes of a file are told from another program's. */
const OURS_KEPT = 4;
/** How long after the app's own work on files the watch's news of it may still come: it gathers for 250 ms. */
const OWN_WORK_TOLD_WITHIN_MS = 1000;

export interface DiskNeeds {
  open(): FileRef[];
  /** Reads the folders again; then `listed` says what is in them. */
  reloadFolders(): Promise<void>;
  listed(file: FileRef): boolean;
  read(file: FileRef): Promise<string | null>;
  write(file: FileRef, text: string): Promise<void>;
  /** What the editor holds of the file, `null` if it holds nothing. */
  inEditor(key: string): string | null;
  replace(key: string, text: string): void;
  /** Drops what was waiting to be saved of the file. */
  forgetSave(file: FileRef): void;
  close(file: FileRef): void;
  changed(): void;
  /**
   * Another program wrote `after` as the file: `before` is what the editor showed of it, now replaced, or `null` for
   * a file it does not show.
   */
  changedOutside(file: FileRef, before: string | null, after: string): void;
}

export interface Disk {
  /** `text` is on disk as the file `key`, as read. */
  seen(key: string, text: string): void;
  /** The app writes `text` as the file `key`: what the watch tells of it is no other program's change. */
  wrote(key: string, text: string): void;
  rename(from: string, to: string): void;
  forget(key: string): void;
  /** Whether `text`, typed in the file `key`, is to be saved: not while the file has parted from its copy on disk. */
  toSave(key: string, text: string): boolean;
  stateOf(key: string): DiskState | null;
  follow(change: FilesChanged): Promise<void>;
  /**
   * Runs `work`, the app's own on the files of `place` (making, moving, deleting them), and for a while after it
   * tells no file of `place` that is not open as changed by another program.
   */
  ownWork<T>(place: Place, work: () => Promise<T>): Promise<T>;
  /** What the notice above the editor says of `file`, with its buttons; `null` while it is as it is on disk. */
  notice(file: FileRef): { message: string; buttons: HTMLElement[]; state: DiskState } | null;
}

const keyOf = (file: FileRef) => `${file.place}/${file.name}`;

export function createDisk(needs: DiskNeeds): Disk {
  /** What is on disk of each open file, as far as the app knows. */
  const onDisk = new Map<string, string>();
  /**
   * The app's own last writes of each file, newest last. The watch tells of a write a while after it, and one saved
   * just before the last may be told after it: still the app's own, not another program's.
   */
  const ours = new Map<string, string[]>();
  const states = new Map<string, DiskState>();

  function wrote(key: string, text: string): void {
    onDisk.set(key, text);
    ours.set(key, [...(ours.get(key) ?? []), text].slice(-OURS_KEPT));
  }
  const part = (file: FileRef, state: DiskState) => {
    states.set(keyOf(file), state);
    needs.forgetSave(file);
  };
  const settle = (file: FileRef) => {
    states.delete(keyOf(file));
    needs.changed();
  };

  /**
   * Takes in what is on disk of an open file now. What the app wrote itself, which the watch tells too, is nothing
   * new; another program's text is shown at once if nothing was typed since the disk was last known, and asks first
   * if something was.
   */
  async function takeIn(file: FileRef): Promise<void> {
    const key = keyOf(file);
    const text = await needs.read(file);
    const typed = needs.inEditor(key);
    if (text === null || typed === null) return;
    const known = onDisk.get(key);
    const state = states.get(key);
    // A file deleted is back; its text decides the rest.
    if (state === "deleted") states.delete(key);
    if (text === known || ours.get(key)?.includes(text)) return;
    onDisk.set(key, text);
    if (text === typed) states.delete(key);
    else if (typed === known && state !== "changed") {
      needs.replace(key, text);
      needs.changedOutside(file, typed, text);
    } else part(file, "changed");
  }

  /** A file the editor does not show, written by another program while the app was not at work on its place. */
  async function newsOf(file: FileRef): Promise<void> {
    const text = await needs.read(file);
    if (text !== null && !busy(file.place)) needs.changedOutside(file, null, text);
  }

  /** The app's own work on the files of each place: how many are going on, and until when the watch's news of them
   * may still come. */
  const working = new Map<Place, number>();
  const quietUntil = new Map<Place, number>();
  const busy = (place: Place) => (working.get(place) ?? 0) > 0 || Date.now() < (quietUntil.get(place) ?? 0);

  async function missing(file: FileRef): Promise<void> {
    await new Promise((done) => setTimeout(done, DELETED_AFTER_MS));
    await needs.reloadFolders();
    const stillOpen = needs.open().some((candidate) => keyOf(candidate) === keyOf(file));
    if (stillOpen && !needs.listed(file)) part(file, "deleted");
  }

  /** The open files of `place` a change of `names` may have touched: a name is a file, or a folder of files. */
  const touched = (place: Place, names: string[]) =>
    needs
      .open()
      .filter((file) => file.place === place && names.some((name) => file.name === name || file.name.startsWith(`${name}/`)));

  return {
    seen: (key, text) => void onDisk.set(key, text),
    wrote,
    rename(from, to) {
      for (const map of [onDisk, ours, states] as Map<string, unknown>[]) {
        if (!map.has(from)) continue;
        map.set(to, map.get(from));
        map.delete(from);
      }
    },
    forget(key) {
      onDisk.delete(key);
      ours.delete(key);
      states.delete(key);
    },
    toSave: (key, text) => !states.has(key) && onDisk.get(key) !== text,
    stateOf: (key) => states.get(key) ?? null,
    async follow(change) {
      const quiet = busy(change.place);
      await needs.reloadFolders();
      const open = touched(change.place, change.names);
      const others = quiet
        ? []
        : change.names
            .map((name): FileRef => ({ place: change.place, name }))
            .filter((file) => isCode(file.name) && needs.listed(file))
            .filter((file) => !open.some((candidate) => keyOf(candidate) === keyOf(file)));
      await Promise.all([
        ...open.map((file) => (needs.listed(file) ? takeIn(file) : missing(file))),
        ...others.map(newsOf),
      ]);
      needs.changed();
    },
    async ownWork(place, work) {
      working.set(place, (working.get(place) ?? 0) + 1);
      try {
        return await work();
      } finally {
        working.set(place, (working.get(place) ?? 1) - 1);
        quietUntil.set(place, Date.now() + OWN_WORK_TOLD_WITHIN_MS);
      }
    },
    notice(file) {
      const key = keyOf(file);
      const typed = needs.inEditor(key) ?? "";
      const button = (label: string, primary: boolean, act: () => Promise<void> | void) =>
        h("button", { class: primary ? "notice-button primary" : "notice-button", onclick: () => void act() }, label);
      if (states.get(key) === "changed") {
        return {
          message: `${file.name} changed on disk while you were typing in it.`,
          state: "changed",
          buttons: [
            button("Use what is on disk", true, () => {
              needs.replace(key, onDisk.get(key) ?? typed);
              settle(file);
            }),
            button("Keep mine", false, async () => {
              wrote(key, typed);
              await needs.write(file, typed);
              settle(file);
            }),
          ],
        };
      }
      const close = button("Close it", false, () => {
        states.delete(key);
        needs.close(file);
      });
      // A file the editor does not show, as a font: there is nothing of it left to save again.
      if (states.get(key) === "deleted" && needs.inEditor(key) === null) {
        return { message: `${file.name} was deleted on disk.`, state: "deleted", buttons: [close] };
      }
      if (states.get(key) === "deleted") {
        return {
          message: `${file.name} was deleted on disk. What the editor shows is all there is of it now.`,
          state: "deleted",
          buttons: [
            button("Save it again", true, async () => {
              wrote(key, typed);
              await needs.write(file, typed);
              settle(file);
              await needs.reloadFolders();
            }),
            close,
          ],
        };
      }
      return null;
    },
  };
}
