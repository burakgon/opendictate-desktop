// Light or dark: as the system has it, unless the user chose one of the two. The styles ask for
// `data-theme`; what is drawn on a canvas asks `light`.

import type { Theme } from "./api";
import { Cell } from "./cell";
import { calm } from "./tick";

const root = document.documentElement;
const dark = window.matchMedia("(prefers-color-scheme: dark)");
export const light = new Cell(false);
let chosen: Theme = "system";

function apply() {
  const name = chosen === "system" ? (dark.matches ? "dark" : "light") : chosen;
  root.dataset.theme = name;
  light.set(name === "light");
}

/** Before anything is shown, and whenever the user chooses. `from`: where that was, on the screen;
 *  the new light spreads from there. */
export function setTheme(theme: Theme, from?: { x: number; y: number }) {
  if (chosen === theme && root.dataset.theme) return;
  chosen = theme;
  const next = theme === "light" || (theme === "system" && !dark.matches);
  if (!from || next === light.value || calm() || !document.startViewTransition) return apply();
  root.style.setProperty("--x", `${from.x}px`);
  root.style.setProperty("--y", `${from.y}px`);
  root.classList.add("turns");
  document.startViewTransition(apply).finished.finally(() => root.classList.remove("turns"));
}

dark.addEventListener("change", apply);
