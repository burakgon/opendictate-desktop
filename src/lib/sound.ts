// What the voices of a meeting look like: how loud it is at each place, and whose voice it is.

import type { Brief, Meeting } from "./api";
import { castOf, castOfNames, SOMEONE, type Cast } from "./people";

export interface Shape {
  /** 0 to 1. */
  level: Float32Array;
  /** Who, by their place in `meeting.speakers`, or -1. */
  who: Int8Array;
}

const noise = (() => {
  let a = 99;
  const table = Float32Array.from({ length: 512 }, () => {
    a = (a * 16807) % 2147483647;
    return a / 2147483647;
  });
  return (x: number) => {
    const i = Math.floor(x);
    const f = x - i;
    const k = f * f * (3 - 2 * f);
    const [p, q] = [table[i & 511], table[(i + 1) & 511]];
    return p + (q - p) * k;
  };
})();
/** Words and syllables, for everything that is finer than the loudness that is kept. */
const syllables = (t: number, own: number, step = 0.05) =>
  0.42 * noise(t * Math.min(0.8, 1 / (step * 11)) + own) + 0.33 * noise(t * Math.min(2.4, 1 / (step * 4)) + own * 3) + 0.25 * noise(t * Math.min(6, 1 / (step * 1.7)) + own * 7);

/** The loudness between two places of the whole, 0 to 1. The backend writes down one letter for
 *  each stretch, `a` for silence and `z` for the loudest. */
function kept(levels: string, from: number, to: number): number {
  const first = Math.min(levels.length - 1, Math.floor(from * levels.length));
  const last = Math.max(first + 1, Math.min(levels.length, Math.ceil(to * levels.length)));
  let most = 0;
  for (let i = first; i < last; i++) most = Math.max(most, levels.charCodeAt(i) - 97);
  return most / 25;
}

/** How long a meeting is, to the end of what was said in it. */
export const lengthOf = (m: Pick<Meeting, "secs" | "lines">) => Math.max(m.secs, m.lines[m.lines.length - 1]?.end ?? 0, 1);

/** The voices of a meeting at `n` places from the beginning to the end. Where the loudness isn't
 *  known, it is made up, each time the same. */
export function shapeOf(m: Meeting, n: number): Shape {
  const level = new Float32Array(n);
  const who = new Int8Array(n).fill(-1);
  const total = lengthOf(m);
  const step = total / n;
  const place = new Map(m.speakers.map((s, i) => [s.id, i]));
  const known = m.state === "transcribing" ? m.written : total;
  let at = 0;
  let last = -1;
  for (let i = 0; i < n; i++) {
    const [from, to] = [i * step, (i + 1) * step];
    while (at < m.lines.length - 1 && m.lines[at].end < from) at++;
    let [best, most] = [-1, 0];
    for (let k = at; k < m.lines.length && m.lines[k].start < to; k++) {
      const part = Math.min(to, m.lines[k].end) - Math.max(from, m.lines[k].start);
      if (part > most) [best, most] = [k, part];
    }
    if (best >= 0) last = place.get(m.lines[best].speaker ?? -1) ?? -1;
    who[i] = last;
    // What comes after that is not known yet.
    if (from > known) who[i] = -1;
    else if (m.levels) level[i] = kept(m.levels, i / n, (i + 1) / n);
    else if (best >= 0) level[i] = Math.max(0.14, Math.min(1, (syllables(from + step / 2, last * 37 + (m.started % 997), step) - 0.2) * 1.9)) * Math.min(1, 0.4 + most / step);
  }
  return { level, who };
}

/** Which line is being said at a moment, or was said last. -1 before the first one. */
export function lineAt(m: Pick<Meeting, "lines">, t: number): number {
  let [a, b] = [0, m.lines.length];
  while (a < b) {
    const mid = (a + b) >> 1;
    if (m.lines[mid].start <= t + 0.04) a = mid + 1;
    else b = mid;
  }
  return a - 1;
}

/** Who speaks at a moment, and how loud. */
export function voiceAt(m: Meeting, t: number): { v: number; who: number } {
  const l = m.lines[lineAt(m, t)];
  // Before the first line there is nobody yet.
  if (!l || t < l.start || t > l.end) return { v: 0, who: -1 };
  const p = (t - l.start) / Math.max(0.1, l.end - l.start);
  const loud = m.levels ? Math.max(0.35, kept(m.levels, t / lengthOf(m), t / lengthOf(m))) : 0.8;
  const v = Math.min(1, 1.25 * Math.sin(Math.PI * p ** 0.7) ** 0.7) * loud * Math.max(0.1, Math.min(1, (syllables(t, (l.speaker ?? 9) * 37) - 0.22) * 1.9));
  return { v, who: m.speakers.findIndex((s) => s.id === l.speaker) };
}

// A meeting as a moon -------------------------------------------------------------------------

const smooth = (x: number) => (x <= 0 ? 0 : x >= 1 ? 1 : x * x * (3 - 2 * x));

/** So many bands of colour every moon of a meeting has, as many as the smallest one has lines. */
const BANDS = 7;
/** Each line is a part of the meeting: lit as far as people were talking, in the colour of whoever
 *  talked most. It is the same picture at every size. */
export function moonOf(b: Brief, rows: number): { v: number; who: Cast }[] {
  const signs = [...b.voices];
  if (!signs.length) return Array.from({ length: rows }, () => ({ v: 0, who: SOMEONE }));
  const cast = castOfNames(b.people);
  const others = cast.filter((c) => !c.me);
  const me = cast.find((c) => c.me);
  // The digits are given out in the order people were heard, and begin again after the eighth.
  const of = (sign: string) => (sign === "0" ? me : sign === "?" ? undefined : others[Number(sign) - 1]) ?? SOMEONE;
  const n = signs.length;
  // A few long waves look like a moon; sixty short ones look like noise.
  const waves = 6;
  const loud = Array.from({ length: waves }, (_, i) => {
    const part = signs.map((s, k) => ({ s, k })).slice(Math.floor((i * n) / waves), Math.floor(((i + 1) * n) / waves));
    const talked = part.filter((x) => x.s !== ".").length / part.length;
    const level = b.levels ? part.reduce((sum, x) => sum + kept(b.levels, x.k / n, (x.k + 1) / n), 0) / part.length : 0.3 + 0.7 * noise(i * 1.7 + (b.started % 9973));
    return level * (0.4 + 0.6 * talked);
  });
  const [high, low] = [Math.max(...loud), Math.min(...loud)];
  const lit = loud.map((x) => ((x - low) / (high - low || 1)) ** 1.1);
  const whose = Array.from({ length: BANDS }, (_, i) => {
    const from = Math.floor((i * n) / BANDS);
    const talked = new Map<string, number>();
    for (const s of signs.slice(from, Math.max(from + 1, Math.floor(((i + 1) * n) / BANDS)))) if (s !== ".") talked.set(s, (talked.get(s) ?? 0) + 1);
    const most = [...talked].sort((x, y) => y[1] - x[1])[0]?.[0];
    return most === undefined ? SOMEONE : of(most);
  });
  return Array.from({ length: rows }, (_, i) => {
    const at = ((i + 0.5) / rows) * waves - 0.5;
    const j = Math.floor(at);
    const f = smooth(at - j);
    return { v: 0.15 + 0.85 * ((lit[Math.max(0, j)] ?? 0) * (1 - f) + (lit[Math.min(waves - 1, j + 1)] ?? 0) * f), who: whose[Math.floor(((i + 0.5) / rows) * BANDS)] };
  });
}

/** Everybody in a meeting, by their place in `meeting.speakers`. */
export const castIn = (m: Meeting) => castOf(m.speakers);
