// The strip inside of a page: the same one that comes over every other app. Its styles stay with it, because it has names
// for things that the window uses for others.

import css from "../styles/overlay.css?inline";
import { Strip } from "./strip";

/** What it needs around it, for its shadow and for the largest it can be. */
export const ROOM = { width: 616, height: 168 };

export function stripIn(host: HTMLElement): Strip {
  const root = host.shadowRoot ?? host.attachShadow({ mode: "open" });
  root.innerHTML = `<style>${css}</style><div id="strip"></div>`;
  return new Strip(root.getElementById("strip")!);
}

/** Where its moon is on the screen. */
export function moonOf(strip: Strip, host: HTMLElement, up = false) {
  const r = host.getBoundingClientRect();
  const v = strip.story.voice;
  return { x: r.left + r.width / 2 + v.x.x + v.moon, y: up ? r.top + 28 + v.h.x / 2 : r.bottom - 28 - v.h.x / 2 };
}

/** Somebody who says a few words, and draws breath. `t` in seconds. */
export function murmur(t: number) {
  const word = Math.abs(Math.sin(t * 7.3) * Math.sin(t * 3.1 + 1)) ** 0.7;
  const silent = (t * 0.55) % 1 > 0.86;
  return { level: silent ? 0 : word * (0.725 + 0.275 * Math.sin(t * 0.9)), hiss: Math.sin(t * 4.1) > 0.82 ? 0.7 : 0.05 };
}
export const SILENCE = { level: 0, hiss: 0 };
