// A word at the foot of the window: something was done, or it went wrong.

import { errorText } from "./api";
import { Cell } from "./cell";

export const said = new Cell<{ text: string; problem: boolean } | null>(null);

let over: number | undefined;
export function say(text: string, problem = false) {
  said.set({ text, problem });
  window.clearTimeout(over);
  over = window.setTimeout(() => said.set(null), problem ? 7000 : 2000);
}

/** For what goes wrong behind the user's back. */
export const failed = (e: unknown) => say(errorText(e), true);
