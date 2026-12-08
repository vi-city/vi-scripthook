import { h, icon, type IconName } from "./dom";

export type MenuItem =
  | { icon: IconName; label: string; key?: string; danger?: boolean; disabled?: boolean; run(): void }
  | "separator";

let open: { menu: HTMLElement; close(): void } | null = null;

export function closeMenu(): void {
  open?.close();
}

/** A menu of `items` at the point `x`, `y` of the window, kept inside it. It goes on a choice, a click elsewhere,
 * Escape, or a scroll. */
export function showMenu(x: number, y: number, items: MenuItem[]): void {
  closeMenu();
  const menu = h("div", { class: "context-menu" });
  menu.setAttribute("role", "menu");
  for (const item of items) {
    if (item === "separator") {
      menu.append(h("div", { class: "separator" }));
      continue;
    }
    const row = h(
      "button",
      {
        class: item.danger ? "item danger" : "item",
        disabled: item.disabled,
        onclick: () => {
          closeMenu();
          item.run();
        },
      },
      icon(item.icon, 14),
      h("span", { class: "label" }, item.label),
      item.key !== undefined && h("span", { class: "key" }, item.key),
    );
    row.setAttribute("role", "menuitem");
    menu.append(row);
  }
  document.body.append(menu);
  const { width, height } = menu.getBoundingClientRect();
  menu.style.left = `${Math.max(4, Math.min(x, window.innerWidth - width - 4))}px`;
  menu.style.top = `${Math.max(4, Math.min(y, window.innerHeight - height - 4))}px`;
  (menu.querySelector("button:not(:disabled)") as HTMLButtonElement | null)?.focus();

  const outside = (event: Event) => {
    if (!menu.contains(event.target as Node)) close();
  };
  const keys = (event: KeyboardEvent) => {
    const buttons = [...menu.querySelectorAll<HTMLButtonElement>("button:not(:disabled)")];
    const at = buttons.indexOf(document.activeElement as HTMLButtonElement);
    if (event.key === "Escape") close();
    else if (event.key === "ArrowDown") buttons[(at + 1) % buttons.length]?.focus();
    else if (event.key === "ArrowUp") buttons[(at - 1 + buttons.length) % buttons.length]?.focus();
    else return;
    event.preventDefault();
  };
  const close = () => {
    menu.remove();
    window.removeEventListener("mousedown", outside, true);
    window.removeEventListener("keydown", keys, true);
    window.removeEventListener("blur", close);
    window.removeEventListener("wheel", close, true);
    open = null;
  };
  window.addEventListener("mousedown", outside, true);
  window.addEventListener("keydown", keys, true);
  window.addEventListener("blur", close);
  window.addEventListener("wheel", close, true);
  open = { menu, close };
}
