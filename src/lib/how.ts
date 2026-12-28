// How the work is done: who hears it, who writes, what is kept. That is chosen where the work is, not in the settings: in a panel
// that comes out of what stands below the light (components/Byline.tsx).

import { Cell } from "./cell";

/** The pages that have work of their own. */
export type Place = "home" | "meetings" | "commands";
export interface Asked {
  of: Place;
  /** The step whose choices are shown, and one of them to point at. */
  step?: string;
  find?: string;
  /** What it comes out of, where that isn't the line on the page. */
  from?: HTMLElement;
  /** The part of the line that was clicked. */
  by?: HTMLElement;
  /** Changes when somebody asks again. */
  n: number;
}
export const how = new Cell<Asked | null>(null);
let n = 0;
export const openHow = (of: Place, more: Omit<Asked, "of" | "n"> = {}) => how.set({ of, ...more, n: ++n });
export const closeHow = () => how.set(null);
