// How things move: like something with weight, and never longer than it takes to look there.

import { isLinux } from "./platform";
import { calm } from "./tick";

/** What comes is out of focus at first. Not on Linux: without a graphics card that takes the
 *  processor so long that nothing seems to move at all. */
export const hazy = (px: number) => (isLinux ? {} : { filter: `blur(${px}px)` });

/** Makes room for something that comes into a list, or closes it again when it goes. Rows that rest don't need anything
 *  for that, so there can be hundreds of them. */
export async function room(el: HTMLElement | null, goes = false) {
  if (!el || calm()) return;
  const all = [
    { height: "0px", opacity: 0, overflow: "hidden" },
    { height: `${el.offsetHeight}px`, opacity: 1, overflow: "hidden" },
  ];
  await el.animate(goes ? all.reverse() : all, { duration: goes ? 200 : 360, easing: "cubic-bezier(0.2, 0.8, 0.2, 1)", fill: goes ? "forwards" : "none" }).finished.catch(() => {});
}

export const quick = { type: "spring", stiffness: 620, damping: 46 } as const;
/** What comes out of a button, like a drop: a little further than it has to, and back. */
export const pops = { type: "spring", stiffness: 540, damping: 31, mass: 0.9 } as const;
export const soft = { type: "spring", stiffness: 320, damping: 34 } as const;
export const rise = (i = 0) =>
  ({
    initial: { opacity: 0, y: 10, ...hazy(3) },
    // At rest nothing of it is left: a filter would keep the headings in it from staying above the bar.
    animate: { opacity: 1, y: 0, ...hazy(0), transitionEnd: { filter: "none" } },
    transition: { type: "spring", stiffness: 340, damping: 34, delay: i * 0.03, opacity: { duration: 0.2, ease: "easeOut", delay: i * 0.03 } },
  }) as const;
/** The first thing on a page. It is there at once, so that going through a list never flickers. */
export const lands = { ...rise(0), initial: { opacity: 0.4, y: 6, ...hazy(2) } } as const;
export const fade = {
  initial: { opacity: 0, ...hazy(6) },
  animate: { opacity: 1, ...hazy(0) },
  exit: { opacity: 0, ...hazy(6), transition: { duration: 0.12 } },
  transition: { duration: 0.26 },
} as const;
