// Following what other programs write, an agent or an IDE: the file comes to the front, its changed lines marked.

import { h } from "./dom";
import type { FileRef } from "./sidebar";

const FOLLOW_KEY = "vi-desktop.follow";
/** How long the note of a change stays. */
const NOTE_MS = 4000;
/** While the person typed this recently, a file another program wrote is opened behind the one in front. */
const TYPING_MS = 3000;

export interface FollowNeeds {
  isOpen(file: FileRef): boolean;
  isActive(file: FileRef): boolean;
  /** Opens `file` with `text`, in front or behind the one in front. */
  open(file: FileRef, text: string, front: boolean): Promise<void>;
  close(file: FileRef): void;
  /** Whether the file has nothing typed in it that is not saved. */
  clean(file: FileRef): boolean;
  /** Marks the lines of the file shown, by its key. */
  flash(key: string, from: number, to: number): void;
}

export interface Follow {
  on(): boolean;
  set(on: boolean): void;
  /** Another program wrote `after` as `file`: `before` is what the editor showed of it, `null` if it showed none. */
  changed(file: FileRef, before: string | null, after: string): Promise<void>;
  /** The person took `file` up (opened it, typed in it): it is no longer a tab that following replaces. */
  kept(file: FileRef): void;
  /** The person typed: for a while, what other programs write opens behind the file in front, not over it. */
  typed(): void;
  /** Whether `file` is the tab following opened last, which the next file it opens replaces. */
  isPreview(file: FileRef): boolean;
}

const keyOf = (file: FileRef) => `${file.place}/${file.name}`;
const same = (one: FileRef | null, other: FileRef) => one !== null && keyOf(one) === keyOf(other);

/** The lines of `after` that differ from `before`, by the lines the two begin and end with in common. */
export function changedLines(before: string, after: string): { from: number; to: number; count: number } | null {
  if (before === after) return null;
  const [was, now] = [before.split("\n"), after.split("\n")];
  let head = 0;
  while (head < was.length && head < now.length && was[head] === now[head]) head++;
  let tail = 0;
  while (tail < was.length - head && tail < now.length - head && was[was.length - 1 - tail] === now[now.length - 1 - tail]) {
    tail++;
  }
  const from = head + 1;
  // Lines only taken out: the line after them is marked.
  const to = Math.max(from, now.length - tail);
  return { from: Math.min(from, now.length), to: Math.min(to, now.length), count: Math.max(now.length - tail - head, was.length - tail - head) };
}

export function createFollow(host: HTMLElement, needs: FollowNeeds): Follow {
  let following = localStorage.getItem(FOLLOW_KEY) === "on";
  let preview: FileRef | null = null;
  let lastTyped = 0;
  const note = h("div", { class: "changed-note" });
  note.hidden = true;
  host.append(note);
  let hideNote = 0;

  const say = (text: string) => {
    note.replaceChildren(h("span", { class: "live" }), h("span", {}, text), h("span", { class: "key" }, "Ctrl+Z"));
    note.hidden = false;
    window.clearTimeout(hideNote);
    hideNote = window.setTimeout(() => {
      note.hidden = true;
    }, NOTE_MS);
  };

  return {
    on: () => following,
    set(on) {
      following = on;
      localStorage.setItem(FOLLOW_KEY, on ? "on" : "off");
    },
    async changed(file, before, after) {
      const front = Date.now() - lastTyped > TYPING_MS;
      if (!needs.isOpen(file)) {
        if (!following) return;
        // The tab following opened last gives way, unless the person took it up meanwhile.
        if (preview && !same(preview, file) && needs.isOpen(preview) && needs.clean(preview)) needs.close(preview);
        await needs.open(file, after, front);
        preview = file;
      } else if (following && front && !needs.isActive(file)) await needs.open(file, after, true);
      if (!needs.isActive(file)) return;
      const lines = before === null ? null : changedLines(before, after);
      if (lines) {
        needs.flash(keyOf(file), lines.from, lines.to);
        say(`Changed on disk just now · ${lines.count} line${lines.count === 1 ? "" : "s"}`);
      } else if (before === null) say(`${file.name}: written on disk just now`);
    },
    kept(file) {
      if (same(preview, file)) preview = null;
    },
    typed() {
      lastTyped = Date.now();
    },
    isPreview: (file) => same(preview, file),
  };
}
