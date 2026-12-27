// One clock for everything that moves by itself. It stands still as long as nothing does.

import { still } from "./platform";

type Step = (now: number, dt: number) => void;
const all = new Set<Step>();
let frame = 0;
let last = 0;
const run = (now: number) => {
  const dt = Math.min(0.05, Math.max(0.001, (now - last) / 1000));
  last = now;
  for (const f of [...all]) f(now, dt);
  frame = all.size ? requestAnimationFrame(run) : 0;
};
export function every(f: Step): () => void {
  all.add(f);
  if (!frame) {
    last = performance.now();
    frame = requestAnimationFrame(run);
  }
  return () => void all.delete(f);
}

/** Whether somebody asked for less motion. */
export const calm = () => still.matches;
/** How far to go towards a goal in `dt` seconds. The greater `k`, the quicker. */
export const ease = (dt: number, k: number) => 1 - Math.exp(-dt * k);
