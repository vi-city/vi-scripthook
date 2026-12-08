import { h, icon } from "./dom";

export interface GameActions {
  element: HTMLElement;
  update(state: { monitorOpen: boolean; canReload: boolean }): void;
}

/** The buttons for the game as a whole, in the title bar beside the window's own: Resources, and Reload scripts. */
export function createGameActions(events: { monitor(): void; reload(): void }): GameActions {
  const monitor = h(
    "button",
    { class: "title-action", title: "What each script costs the game", onclick: () => events.monitor() },
    icon("activity", 13),
    h("span", {}, "Resources"),
  );
  const reload = h(
    "button",
    { class: "title-action", title: "Stop every script and load the scripts folder again", onclick: () => events.reload() },
    icon("reload", 13),
    h("span", {}, "Reload scripts"),
    h("span", { class: "key" }, "F11"),
  );
  const element = h("div", { class: "title-actions" }, monitor, reload, h("span", { class: "divider" }));
  return {
    element,
    update({ monitorOpen, canReload }) {
      monitor.classList.toggle("on", monitorOpen);
      reload.disabled = !canReload;
    },
  };
}
