// The question that the system asks in its own window before something is gone for good.

import mark from "../art/icon.webp";

export function ask(title: string, text: string, yes: string): Promise<boolean> {
  return new Promise((says) => {
    const box = document.createElement("dialog");
    box.className = "dialog alert";
    box.setAttribute("aria-label", title);
    const img = Object.assign(new Image(), { src: mark, alt: "", width: 56, height: 56 });
    const h = Object.assign(document.createElement("h2"), { textContent: title });
    const p = Object.assign(document.createElement("p"), { textContent: text });
    const row = Object.assign(document.createElement("div"), { className: "actions" });
    const end = (is: boolean) => {
      box.close();
      box.remove();
      says(is);
    };
    for (const [name, is] of [["Cancel", false], [yes, true]] as const) {
      const b = Object.assign(document.createElement("button"), { type: "button", textContent: name, className: is ? "press bad" : "press" });
      b.addEventListener("click", () => end(is));
      row.append(b);
    }
    box.addEventListener("cancel", (e) => (e.preventDefault(), end(false)));
    box.append(img, h, p, row);
    (document.querySelector(".desk") ?? document.body).append(box);
    box.showModal();
    (row.firstChild as HTMLElement).focus();
  });
}
