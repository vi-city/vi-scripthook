// Following what other programs do to the open files on disk: an edit shows in the editor, and one that meets what
// is still being typed, or a file deleted, asks what to do.

import type { FilesChanged, Place } from "./backend";
import { h } from "./dom";
import type { FileRef } from "./sidebar";

/** How an open file stands with its copy on disk, when they part. */
export type DiskState = "changed" | "deleted";

/** How long a file missing from its folder is waited for before it counts as deleted: a move by the app itself is a
 * removal and a new file, which the tab follows meanwhile. */
const DELETED_AFTER_MS = 500;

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
}

export interface Disk {
  /** `text` is now on disk as the file `key`, by the app's own hand or as read. */
  seen(key: string, text: string): void;
  rename(from: string, to: string): void;
  forget(key: string): void;
  /** Whether `text`, typed in the file `key`, is to be saved: not while the file has parted from its copy on disk. */
  toSave(key: string, text: string): boolean;
  stateOf(key: string): DiskState | null;
  follow(change: FilesChanged): Promise<void>;
  /** What the notice above the editor says of `file`, with its buttons; `null` while it is as it is on disk. */
  notice(file: FileRef): { message: string; buttons: HTMLElement[]; state: DiskState } | null;
}

const keyOf = (file: FileRef) => `${file.place}/${file.name}`;

export function createDisk(needs: DiskNeeds): Disk {
  /** What is on disk of each open file, as far as the app knows. */
  const onDisk = new Map<string, string>();
  const states = new Map<string, DiskState>();

  const part = (file: FileRef, state: DiskState) => {
    states.set(keyOf(file), state);
    needs.forgetSave(file);
  };
  const settle = (file: FileRef) => {
    states.delete(keyOf(file));
    needs.changed();
  };

  /** Takes in what is on disk of an open file now: shown at once, unless what is typed differs from both. */
  async function takeIn(file: FileRef): Promise<void> {
    const key = keyOf(file);
    const text = await needs.read(file);
    const typed = needs.inEditor(key);
    if (text === null || typed === null) return;
    const known = onDisk.get(key);
    onDisk.set(key, text);
    if (text === typed) states.delete(key);
    else if (typed === known && states.get(key) !== "changed") {
      states.delete(key);
      needs.replace(key, text);
    } else part(file, "changed");
  }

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
    rename(from, to) {
      for (const map of [onDisk, states] as Map<string, unknown>[]) {
        if (!map.has(from)) continue;
        map.set(to, map.get(from));
        map.delete(from);
      }
    },
    forget(key) {
      onDisk.delete(key);
      states.delete(key);
    },
    toSave: (key, text) => !states.has(key) && onDisk.get(key) !== text,
    stateOf: (key) => states.get(key) ?? null,
    async follow(change) {
      await needs.reloadFolders();
      await Promise.all(touched(change.place, change.names).map((file) => (needs.listed(file) ? takeIn(file) : missing(file))));
      needs.changed();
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
              await needs.write(file, typed);
              onDisk.set(key, typed);
              settle(file);
            }),
          ],
        };
      }
      if (states.get(key) === "deleted") {
        return {
          message: `${file.name} was deleted on disk. What the editor shows is all there is of it now.`,
          state: "deleted",
          buttons: [
            button("Save it again", true, async () => {
              await needs.write(file, typed);
              onDisk.set(key, typed);
              settle(file);
              await needs.reloadFolders();
            }),
            button("Close it", false, () => {
              states.delete(key);
              needs.close(file);
            }),
          ],
        };
      }
      return null;
    },
  };
}
