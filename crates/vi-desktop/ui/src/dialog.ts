import { h, icon } from "./dom";

export type Ask = {
  title: string;
  body: string;
  confirm: string;
  keep?: string;
  danger?: boolean;
  /** A box to tick, as `Don't warn me again`. */
  check?: string;
};

export type Answer = { confirmed: boolean; checked: boolean };

/** A question over the window, answered by its buttons, Enter or Escape. */
export function ask(question: Ask): Promise<Answer> {
  return new Promise((resolve) => {
    const box = h("input");
    box.type = "checkbox";
    const finish = (confirmed: boolean) => {
      veil.remove();
      window.removeEventListener("keydown", keys, true);
      resolve({ confirmed, checked: box.checked });
    };
    const keys = (event: KeyboardEvent) => {
      if (event.key === "Escape") finish(false);
      else if (event.key === "Enter") finish(true);
      else return;
      event.preventDefault();
      event.stopPropagation();
    };
    const confirm = h(
      "button",
      { class: question.danger ? "dialog-button danger" : "dialog-button primary", onclick: () => finish(true) },
      question.confirm,
    );
    const veil = h(
      "div",
      { class: "dialog-veil" },
      h(
        "div",
        { class: "dialog" },
        h("div", { class: "dialog-head" }, icon("warn", 18), h("span", {}, question.title)),
        h("div", { class: "dialog-body" }, question.body),
        question.check !== undefined && h("label", { class: "dialog-check" }, box, question.check),
        h(
          "div",
          { class: "dialog-buttons" },
          h("button", { class: "dialog-button", onclick: () => finish(false) }, question.keep ?? "Cancel"),
          confirm,
        ),
      ),
    );
    veil.addEventListener("mousedown", (event) => {
      if (event.target === veil) finish(false);
    });
    window.addEventListener("keydown", keys, true);
    document.body.append(veil);
    confirm.focus();
  });
}
