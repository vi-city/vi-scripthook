import { h } from "./dom";

const WIDTH_KEY = "vi-desktop.sidebar-width";
const DEFAULT_PX = 248;
const MIN_PX = 180;

/** Lets the right edge of `sidebar` be dragged, between 180px and half the window; a double click puts it back. */
export function resizable(app: HTMLElement, sidebar: HTMLElement): void {
  const clamp = (px: number) => Math.round(Math.min(Math.max(px, MIN_PX), Math.max(MIN_PX, window.innerWidth / 2)));
  const apply = (px: number) => app.style.setProperty("--sidebar-width", `${clamp(px)}px`);
  const saved = Number(localStorage.getItem(WIDTH_KEY));
  apply(saved > 0 ? saved : DEFAULT_PX);

  const handle = h("div", { class: "sidebar-resizer", title: "Drag to resize, double-click to reset" });
  handle.addEventListener("pointerdown", (event) => {
    if (event.button !== 0) return;
    event.preventDefault();
    handle.setPointerCapture(event.pointerId);
    handle.classList.add("dragging");
    const left = sidebar.getBoundingClientRect().left;
    const move = (next: PointerEvent) => apply(next.clientX - left);
    const stop = () => {
      handle.classList.remove("dragging");
      handle.removeEventListener("pointermove", move);
      handle.removeEventListener("pointerup", stop);
      handle.removeEventListener("lostpointercapture", stop);
      localStorage.setItem(WIDTH_KEY, String(sidebar.getBoundingClientRect().width));
    };
    handle.addEventListener("pointermove", move);
    handle.addEventListener("pointerup", stop);
    handle.addEventListener("lostpointercapture", stop);
  });
  handle.addEventListener("dblclick", () => {
    apply(DEFAULT_PX);
    localStorage.removeItem(WIDTH_KEY);
  });
  // A window made narrower may leave the sidebar wider than half of it.
  window.addEventListener("resize", () => apply(sidebar.getBoundingClientRect().width));
  sidebar.append(handle);
}
