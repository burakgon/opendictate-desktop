// What one person says until the next one speaks.

import type { Line } from "./api";

export interface Turn {
  speaker: number | null;
  /** Lines `from` up to `to`, without that one. */
  from: number;
  to: number;
}

/** In pieces that are not too long to read. */
export function turnsOf(lines: Line[], from = 0): Turn[] {
  const out: Turn[] = [];
  for (let i = from; i < lines.length; i++) {
    const l = lines[i];
    const last = out[out.length - 1];
    if (last && last.speaker === l.speaker && l.start - lines[i - 1].end < 5 && l.start - lines[last.from].start < 75) last.to = i + 1;
    else out.push({ speaker: l.speaker, from: i, to: i + 1 });
  }
  return out;
}
