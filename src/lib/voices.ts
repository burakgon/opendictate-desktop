// Voices as colour: who speaks when, and how loud, as bars. The user is the colour of ink; the
// others take theirs in the order in which they were first heard. See styles/colours.css.

import { onPaint } from "./theme";

/** Instead of the number of a colour: nobody speaks, or somebody nobody can tell. */
export const NOBODY = -1;
export const UNKNOWN = -2;

const COLOURS = 9;

/** The sign of a voice: the three bars of the logo, each time in other proportions. */
export const SHAPES = [
  [6, 14, 9],
  [9, 14, 5],
  [13, 6, 11],
  [5, 10, 14],
  [12, 14, 7],
  [7, 12, 14],
  [14, 9, 12],
  [14, 11, 6],
  [8, 14, 12],
];

/** The colour of everyone in a meeting, by their number in it. */
export function coloursOf(people: { id: number; me: boolean }[]): Map<number, number> {
  let next = 0;
  return new Map(people.map((p) => [p.id, p.me ? 0 : 1 + (next++ % (COLOURS - 1))]));
}

/** For CSS: `v` for bars and marks, `t` for text. */
export const colour = (who: number | undefined, kind: "v" | "t" = "v") => (who === undefined || who < 0 ? "var(--ink-3)" : `var(--${kind}${who})`);

export interface Bar {
  /** The number of a colour, NOBODY or UNKNOWN. */
  who: number;
  /** How loud, 0 to 1. */
  v: number;
  /** The middle of it, in seconds. */
  t: number;
  /** Which line of the transcript it belongs to. */
  line: number | null;
}

export interface Spoken {
  start: number;
  end: number;
  /** The number of a colour, or UNKNOWN. */
  who: number;
}

function dice(seed: number) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** Loudness as the backend writes it down: one letter for each stretch, `a` for silence, `z` for the loudest. */
function loudness(levels: string, from: number, to: number): number {
  const first = Math.min(levels.length - 1, Math.floor(from * levels.length));
  const last = Math.max(first + 1, Math.min(levels.length, Math.ceil(to * levels.length)));
  let most = 0;
  for (let i = first; i < last; i++) most = Math.max(most, levels.charCodeAt(i) - 97);
  return most / 25;
}

/** `n` bars for what was said in `secs` seconds. Where the loudness isn't known, it is made up. */
export function barsOf(lines: Spoken[], secs: number, n: number, levels: string, seed = 7): Bar[] {
  const roll = dice(seed);
  const step = secs / n;
  const out: Bar[] = [];
  let at = 0;
  for (let i = 0; i < n; i++) {
    const from = i * step;
    const to = from + step;
    while (at < lines.length - 1 && lines[at].end < from) at++;
    let best: number | null = null;
    let most = 0;
    for (let k = at; k < lines.length && lines[k].start < to; k++) {
      const part = Math.min(to, lines[k].end) - Math.max(from, lines[k].start);
      if (part > most) [best, most] = [k, part];
    }
    const wave = 0.5 + 0.28 * Math.sin(i * 0.93 + seed) + 0.22 * Math.sin(i * 2.31 + seed * 3);
    const made = (0.24 + 0.76 * wave * (0.55 + 0.45 * roll())) * Math.min(1, 0.35 + most / step);
    const v = best === null ? 0 : levels ? Math.max(0.12, loudness(levels, i / n, (i + 1) / n)) : Math.min(1, made);
    out.push({ who: best === null ? NOBODY : lines[best].who, v, t: from + step / 2, line: best });
  }
  return out;
}

/** The bars of the small print in the list, from what the backend sends for it (see `Brief`). */
export function smallBars(voices: string, levels: string, n: number, seed: number): Bar[] {
  const lines = [...voices].map((c, i) => ({ start: i, end: i + 1, who: c === "?" ? UNKNOWN : Number(c) }));
  return barsOf(
    lines.filter((l) => !Number.isNaN(l.who)),
    voices.length,
    n,
    levels,
    seed,
  );
}

let palette: { voices: string[]; faint: string; unknown: string; rec: string; ink: string } | null = null;
onPaint(() => (palette = null));
/** The colours of the moment. Drawings can't use variables. */
export function colours() {
  if (!palette) {
    const s = getComputedStyle(document.documentElement);
    const of = (name: string) => s.getPropertyValue(name).trim();
    palette = { voices: SHAPES.map((_, i) => of(`--v${i}`)), faint: of("--dot"), unknown: of("--ink-3"), rec: of("--rec"), ink: of("--ink") };
  }
  return palette;
}

interface Drawing {
  w: number;
  h: number;
  /** From one bar to the next, and how thick each is. */
  pitch: number;
  thick: number;
  /** How strongly a bar is shown. */
  tone?: (bar: Bar, i: number) => number;
  /** Pixels for each of the screen's. */
  scale?: number;
  /** The height of silence. */
  floor?: number;
  /** Pushes bars aside; then the loudest is `tall`, and `grow` higher in the middle of the swelling. */
  warp?: (x: number) => { x: number; wide: number; k: number };
  tall?: number;
  grow?: number;
}

export function drawBars(canvas: HTMLCanvasElement, bars: Bar[], { w, h, pitch, thick, tone, scale = 1, floor = 3, warp, tall: most = h, grow = 0 }: Drawing) {
  const dpr = (window.devicePixelRatio || 1) * scale;
  const [cw, ch] = [Math.round(w * dpr), Math.round(h * dpr)];
  if (canvas.width !== cw || canvas.height !== ch) [canvas.width, canvas.height] = [cw, ch];
  const g = canvas.getContext("2d");
  if (!g) return;
  const { voices, faint, unknown } = colours();
  g.setTransform(dpr, 0, 0, dpr, 0, 0);
  g.clearRect(0, 0, w, h);
  bars.forEach((b, i) => {
    let x = i * pitch;
    if (x > w) return;
    let tall = b.who === NOBODY ? floor : Math.max(floor, b.v * most);
    let wide = thick;
    if (warp) {
      const at = warp(x + thick / 2);
      wide = Math.max(1.6, thick * Math.min(2, at.wide));
      tall = Math.max(wide, tall * (1 + grow * at.k * at.k * (3 - 2 * at.k)));
      x = at.x - wide / 2;
    }
    g.globalAlpha = tone ? tone(b, i) : 1;
    g.fillStyle = b.who === NOBODY ? faint : (voices[b.who] ?? unknown);
    // `roundRect` only came with Safari 16, and macOS 12 has an older one.
    const r = Math.min(wide, tall) / 2;
    g.beginPath();
    g.arc(x + wide / 2, (h - tall) / 2 + r, r, Math.PI, 0);
    g.arc(x + wide / 2, (h + tall) / 2 - r, r, 0, Math.PI);
    g.fill();
  });
  g.globalAlpha = 1;
}
