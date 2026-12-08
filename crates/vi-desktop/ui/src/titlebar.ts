import { h, icon } from "./dom";

export interface GameActions {
  element: HTMLElement;
  update(state: { following: boolean; monitorOpen: boolean; canReload: boolean }): void;
}

export interface GameActionEvents {
  /** Turns following the files other programs write on or off. */
  follow(on: boolean): void;
  monitor(): void;
  reload(): void;
}

/**
 * The buttons in the title bar beside the window's own: Follow changes, and for the game as a whole, Resources and
 * Reload scripts.
 */
export function createGameActions(events: GameActionEvents): GameActions {
  let following = false;
  const follow = h(
    "button",
    {
      class: "title-action",
      title: "Show each file another program writes, an agent or an IDE, as it is written",
      onclick: () => events.follow(!following),
    },
    icon("eye", 13),
    h("span", {}, "Follow changes"),
  );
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
  const element = h("div", { class: "title-actions" }, follow, monitor, reload, h("span", { class: "divider" }));
  return {
    element,
    update(state) {
      following = state.following;
      follow.classList.toggle("on", following);
      monitor.classList.toggle("on", state.monitorOpen);
      reload.disabled = !state.canReload;
    },
  };
}
