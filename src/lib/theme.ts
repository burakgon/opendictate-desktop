// Light or dark: as the system has it, unless the user chose one of the two. Only the first start is always at night.
// The styles ask for `data-theme`; what is drawn on a canvas asks `light`.

import type { Theme } from "./api";
import { Cell } from "./cell";
import { calm } from "./tick";

const root = document.documentElement;
const dark = window.matchMedia("(prefers-color-scheme: dark)");
export const light = new Cell(false);
let chosen: Theme = "system";
let night = false;

function apply() {
  const name = night ? "dark" : chosen === "system" ? (dark.matches ? "dark" : "light") : chosen;
  root.dataset.theme = name;
  light.set(name === "light");
}

/** A place in the window, where somebody clicked for example. */
export type Place = { x: number; y: number };

/** Changes what is shown. The new picture spreads from where that was asked for, until it has reached every corner. */
export function spread(change: () => void, from?: Place, ms = 480) {
  if (!from || calm() || !document.startViewTransition) return change();
  const far = Math.hypot(Math.max(from.x, window.innerWidth - from.x), Math.max(from.y, window.innerHeight - from.y));
  const how = { "--x": `${from.x}px`, "--y": `${from.y}px`, "--far": `${far}px`, "--long": `${ms}ms` };
  for (const [name, value] of Object.entries(how)) root.style.setProperty(name, value);
  root.classList.add("turns");
  document.startViewTransition(change).finished.finally(() => root.classList.remove("turns"));
}

/** Before anything is shown, and whenever the user chooses. */
export function setTheme(theme: Theme, from?: Place) {
  if (chosen === theme && root.dataset.theme) return;
  chosen = theme;
  const next = theme === "light" || (theme === "system" && !dark.matches);
  spread(apply, next === light.value ? undefined : from);
}

/** From now on it is dark, whatever has been chosen, until what this returns is called. */
export function nightfall() {
  night = true;
  apply();
  return () => {
    night = false;
    apply();
  };
}

dark.addEventListener("change", apply);
