// Several rows at once. A click on the picture of a row takes it, or "Select" above the list, or ⌘ and a click. From then on a
// click on any row takes it, and what can be done with all of them floats below the page.

import { AnimatePresence, motion } from "motion/react";
import { useEffect, type MouseEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { Cell, useCell } from "../lib/cell";
import { quick, soft } from "../lib/move";
import { isMac } from "../lib/platform";
import { Close } from "./icons";
import { cx } from "./ui";

/** Nothing: nobody is picking. */
export const picked = new Cell<ReadonlySet<string> | null>(null);
/** All there are, in their order, and the one that was taken last. */
let order: string[] = [];
let last: string | null = null;

export const endPicking = () => picked.set(null);
export function pick(key: string, along = false) {
  const now = new Set(picked.value ?? []);
  const [a, b] = [order.indexOf(last ?? ""), order.indexOf(key)];
  if (along && a >= 0 && b >= 0) for (const k of order.slice(Math.min(a, b), Math.max(a, b) + 1)) now.add(k);
  else if (!now.delete(key)) now.add(key);
  last = key;
  picked.set(now);
}

/** What the rows of a page are, from the first to the last. */
export function usePickable(keys: string[]) {
  useEffect(() => {
    order = keys;
    // What is gone from the list can't be taken any more.
    const now = picked.value;
    if (now && [...now].some((k) => !keys.includes(k))) picked.set(new Set([...now].filter((k) => keys.includes(k))));
  }, [keys]);
  useEffect(() => endPicking, []);
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (!picked.value || (e.target as HTMLElement).closest?.("input, textarea, [contenteditable], dialog, .sheet")) return;
      if (e.key === "Escape") endPicking();
      else if (e.key.toLowerCase() === "a" && (isMac ? e.metaKey : e.ctrlKey)) (e.preventDefault(), picked.set(new Set(order)));
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, []);
}
export const usePicking = () => useCell(picked, (p) => !!p);
export const usePicked = (key: string) => useCell(picked, (p) => !!p?.has(key));

/** A click on a row takes it, if somebody is picking. Then nothing else happens. */
export function takesIt(e: MouseEvent, key: string): boolean {
  if (!picked.value && !(isMac ? e.metaKey : e.ctrlKey)) return false;
  pick(key, e.shiftKey);
  return true;
}

/** It lies over the picture of a row. */
export function PickIt({ k, name }: { k: string; name: string }) {
  const is = usePicked(k);
  const on = usePicking();
  return (
    <button type="button" role="checkbox" aria-checked={is} aria-label={`Select ${name}`} tabIndex={on ? 0 : -1} className={cx("picks-it", is && "is")} onClick={(e) => pick(k, e.shiftKey)}>
      <i>
        <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="2.1" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
          <motion.path d="m3.8 8.4 2.9 2.9 5.6-6.200" initial={false} animate={{ pathLength: is ? 1 : 0, opacity: is ? 1 : 0 }} transition={{ duration: is ? 0.2 : 0.08, ease: "easeOut" }} />
        </svg>
      </i>
    </button>
  );
}

/** Above a list. */
export function Select() {
  const on = usePicking();
  return (
    <button type="button" className={cx("pull selects", on && "on")} aria-pressed={on} onClick={() => (on ? endPicking() : picked.set(new Set()))}>
      {on ? "Done" : "Select"}
    </button>
  );
}

/** `children`: what can be done with them. */
export function PickBar({ all, children }: { all: number; children: (keys: string[]) => ReactNode }) {
  const now = picked.use();
  const n = now?.size ?? 0;
  const pane = document.querySelector("main.pane");
  if (!pane) return null;
  return createPortal(
    <AnimatePresence>
      {now && (
        <motion.div key="picks" className="player picks-bar" role="toolbar" aria-label="What is selected" data-lens="panel" initial={{ opacity: 0, y: 34, x: "-50%", scale: 0.94 }} animate={{ opacity: 1, y: 0, x: "-50%", scale: 1 }} exit={{ opacity: 0, y: 26, x: "-50%", scale: 0.97, transition: { duration: 0.14 } }} transition={soft}>
          <button type="button" className="icon" aria-label="Stop selecting" onClick={endPicking}>
            <Close />
          </button>
          <span className="how-many" aria-live="polite">
            <span className="count-of">
              <AnimatePresence mode="popLayout" initial={false}>
                <motion.b key={n} initial={{ opacity: 0, y: 9 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, y: -9 }} transition={quick}>
                  {n}
                </motion.b>
              </AnimatePresence>
            </span>
            selected
          </span>
          <button type="button" className="text-button" onClick={() => picked.set(new Set(n === all ? [] : order))}>
            {n === all ? "None" : "All"}
          </button>
          <span className="acts" data-none={!n || undefined}>
            {children(order.filter((k) => now.has(k)))}
          </span>
        </motion.div>
      )}
    </AnimatePresence>,
    pane,
  );
}
