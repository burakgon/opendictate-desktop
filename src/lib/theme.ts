// Light or dark: as the system has it, unless the user chose one of the two. The styles ask for
// `data-theme`; what is drawn on a canvas is told when it changes.

import { useEffect, useRef } from "react";
import type { Theme } from "./api";

const root = document.documentElement;
const dark = window.matchMedia("(prefers-color-scheme: dark)");
const painters = new Set<() => void>();
let chosen: Theme = "system";

function apply() {
  const name = chosen === "system" ? (dark.matches ? "dark" : "light") : chosen;
  if (root.dataset.theme === name) return;
  root.dataset.theme = name;
  painters.forEach((paint) => paint());
}

/** Before anything is shown, and whenever the user chooses. */
export function setTheme(theme: Theme) {
  chosen = theme;
  apply();
}

export const isDark = () => root.dataset.theme === "dark";

/** Calls `paint` whenever the colours have changed. Returns how to stop that. */
export function onPaint(paint: () => void): () => void {
  painters.add(paint);
  return () => void painters.delete(paint);
}

export function usePaint(paint: () => void) {
  const ref = useRef(paint);
  ref.current = paint;
  useEffect(() => onPaint(() => ref.current()), []);
}

dark.addEventListener("change", apply);
