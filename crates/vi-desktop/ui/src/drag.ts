import type { Place } from "./backend";
import { h, icon } from "./dom";

/** A file or folder of the tree being moved, by its path in its place. */
export type Dragged = { place: Place; path: string; folder: boolean };

/** How far the pointer goes before a press on a row is a drag and not a click. */
const DRAG_PX = 4;

const baseName = (path: string) => path.slice(path.lastIndexOf("/") + 1);
const parentOf = (path: string) => path.slice(0, path.lastIndexOf("/"));

/** Where `dragged` ends up dropped into the folder `into` ("" for the top of its place), or `null` where it cannot go. */
export function destination(dragged: Dragged, into: string): string | null {
  if (parentOf(dragged.path) === into) return null;
  if (dragged.folder && (into === dragged.path || into.startsWith(`${dragged.path}/`))) return null;
  return into === "" ? baseName(dragged.path) : `${into}/${baseName(dragged.path)}`;
}

/** What a row a drag is over stands for: the place it is in and the folder something dropped on it goes into. */
function dropOf(row: HTMLElement): { place: Place; into: string } | null {
  const place = row.dataset.place as Place | undefined;
  if (place === undefined) return null;
  if (row.dataset.root !== undefined) return { place, into: "" };
  if (row.dataset.folder !== undefined) return { place, into: row.dataset.folder };
  if (row.dataset.file !== undefined) return { place, into: parentOf(row.dataset.file) };
  return null;
}

/**
 * Rows with `data-drag` in `root` are moved by dragging them onto a folder, a file (into its folder) or the row of
 * their place. `drop` is called with where to; a press that does not move is left a click.
 */
export function treeDragging(root: HTMLElement, drop: (dragged: Dragged, into: string) => void): { paint(): void } {
  let drag: { dragged: Dragged; ghost: HTMLElement; into: string | null } | null = null;

  const paint = () => {
    for (const marked of root.querySelectorAll(".drag-source, .drop-target")) {
      marked.classList.remove("drag-source", "drop-target");
    }
    if (drag === null) return;
    const { dragged, into } = drag;
    for (const row of root.querySelectorAll<HTMLElement>(".row[data-place]")) {
      if (row.dataset.place !== dragged.place) continue;
      const path = row.dataset.folder ?? row.dataset.file;
      if (path === dragged.path) row.classList.add("drag-source");
      if (into === null) continue;
      const inside = into === "" ? row.dataset.root !== undefined : path === into || path?.startsWith(`${into}/`);
      if (inside) row.classList.add("drop-target");
    }
  };

  const over = (x: number, y: number) => {
    if (drag === null) return;
    drag.ghost.style.transform = `translate(${x + 12}px, ${y + 10}px)`;
    const row = document.elementFromPoint(x, y)?.closest<HTMLElement>(".row");
    const target = row && root.contains(row) ? dropOf(row) : null;
    drag.into =
      target !== null && target.place === drag.dragged.place && destination(drag.dragged, target.into) !== null
        ? target.into
        : null;
    const to = drag.ghost.querySelector<HTMLElement>(".to");
    if (to) to.textContent = drag.into === null ? "" : `to ${drag.into === "" ? drag.dragged.place : baseName(drag.into)}`;
    paint();
  };

  const end = (dropped: boolean) => {
    if (drag === null) return;
    const { dragged, into, ghost } = drag;
    drag = null;
    ghost.remove();
    document.body.classList.remove("dragging-row");
    paint();
    // The click that ends a drag, which comes before any timer, is not one on the row under it.
    window.addEventListener("click", stopClick, true);
    setTimeout(() => window.removeEventListener("click", stopClick, true), 0);
    if (dropped && into !== null) drop(dragged, into);
  };
  const stopClick = (event: Event) => event.stopPropagation();

  root.addEventListener("pointerdown", (event) => {
    if (event.button !== 0) return;
    const row = (event.target as HTMLElement).closest<HTMLElement>(".row[data-drag]");
    if (!row || (event.target as HTMLElement).closest("button, input")) return;
    const place = row.dataset.place as Place;
    const folder = row.dataset.folder !== undefined;
    const path = row.dataset.folder ?? row.dataset.file ?? "";
    const [startX, startY] = [event.clientX, event.clientY];

    const move = (next: PointerEvent) => {
      if (drag === null) {
        if (Math.hypot(next.clientX - startX, next.clientY - startY) < DRAG_PX) return;
        const ghost = h(
          "div",
          { class: "drag-ghost" },
          icon(folder ? "folder" : "file", 14),
          h("span", { class: "name" }, baseName(path)),
          h("span", { class: "to" }),
        );
        document.body.append(ghost);
        document.body.classList.add("dragging-row");
        drag = { dragged: { place, path, folder }, ghost, into: null };
      }
      over(next.clientX, next.clientY);
    };
    const up = () => {
      stop();
      end(true);
    };
    const key = (next: KeyboardEvent) => {
      if (next.key !== "Escape") return;
      next.preventDefault();
      stop();
      end(false);
    };
    const stop = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("keydown", key, true);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("keydown", key, true);
  });

  return { paint };
}
