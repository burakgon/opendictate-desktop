// A word at the foot of the window: something was done, or it went wrong.

import { errorText } from "./api";
import { Cell } from "./cell";

/** What can still be done about it, as long as it is there. */
export interface Act {
  name: string;
  does: () => void;
}
export const said = new Cell<{ text: string; problem: boolean; act?: Act } | null>(null);

let over: number | undefined;
export function say(text: string, problem = false, act?: Act) {
  said.set({ text, problem, act });
  window.clearTimeout(over);
  over = window.setTimeout(() => said.set(null), problem || act ? 7000 : 2000);
}

/** For what goes wrong behind the user's back. */
export const failed = (e: unknown) => say(errorText(e), true);
