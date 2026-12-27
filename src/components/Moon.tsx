// The moon of OpenDictate: lines, lit from the left. Whatever goes on is seen in it. It listens, writes, plays,
// loads and is full. Every line is a spring, so it goes from one to the other without a break.

import { useEffect, useLayoutEffect, useRef, type CSSProperties } from "react";
import { fitted } from "../lib/bars";
import { light } from "../lib/theme";
import { calm, ease, every } from "../lib/tick";

export interface Lit {
  /** How far the line is lit, 0 to 1. */
  v: number;
  /** How bright it is, 0 to 1. */
  a?: number;
  /** As #rrggbb. Without it, it has the colour of the text around it. */
  colour?: string;
}
/** What line `i` of `rows` goes to. `t` are seconds. */
export type Goal = (i: number, rows: number, t: number) => Lit;

/** The moon of the app's icon, as parts of its width: how thick a line is, and how far it is to the next one. */
const [THICK, STEP] = [56 / 584, 88 / 584];
/** Its light comes from above and falls off slowly. */
function lightOf(c: CanvasRenderingContext2D, s: number): CanvasGradient {
  const r = s / 2;
  const g = c.createRadialGradient(r * 0.68, r * 0.54, 0, r * 0.68, r * 0.54, r * 1.83);
  for (let i = 0; i <= 12; i++) {
    const f = Math.max(0, (i / 12 - 0.32) / 0.68);
    const v = Math.round(255 - 109 * f * f * (3 - 2 * f));
    g.addColorStop(i / 12, `rgb(${v} ${v} ${v})`);
  }
  return g;
}

const rgb = (c: string): [number, number, number] => {
  if (c[0] === "#") {
    const n = parseInt(c.slice(1), 16);
    return [n >> 16, (n >> 8) & 255, n & 255];
  }
  const m = c.match(/[\d.]+/g) ?? [255, 255, 255];
  return [+m[0], +m[1], +m[2]];
};

class Art {
  goal: Goal = () => ({ v: 0 });
  live = false;
  /** Seconds from one line to the next. */
  step = 0.03;
  dark = 0.15;
  /** How the springs are: the stiffer, the more it follows a voice. */
  stiff = 170;
  /** It is the star of commands, as in the strip. It turns over to become one, and goes on turning while it works. */
  star = false;
  turns = false;
  /** It is the one of the app's icon. */
  own = false;
  private face = -1;
  private fast = 0;
  private spins = 0;
  private v: Float32Array;
  private d: Float32Array;
  private a: Float32Array;
  private c: Float32Array;
  private canvas: HTMLCanvasElement | null = null;
  private ink: [number, number, number] = [255, 255, 255];
  private off: (() => void) | null = null;
  private since = 0;
  private held: Lit[];
  constructor(
    readonly rows: number,
    private size: number,
    opens: boolean,
  ) {
    this.v = new Float32Array(rows).fill(opens ? 0 : -1);
    this.d = new Float32Array(rows);
    this.a = new Float32Array(rows).fill(opens ? 0 : 1);
    this.c = new Float32Array(rows * 3).fill(-1);
    this.held = Array.from({ length: rows }, () => ({ v: 0, a: 0 }));
  }
  attach(canvas: HTMLCanvasElement, size: number) {
    this.canvas = canvas;
    this.size = size;
    this.wake();
  }
  leave() {
    this.off?.();
    this.off = null;
    this.canvas = null;
  }
  /** The goal is a new one. */
  wake() {
    if (!this.canvas) return;
    this.ink = rgb(getComputedStyle(this.canvas).color);
    this.since = performance.now();
    if (this.face < 0) this.face = this.star ? 1 : 0;
    // What is there for the first time without coming in is simply there.
    for (let i = 0; i < this.rows; i++)
      if (this.v[i] < 0) {
        const g = this.goal(i, this.rows, 0);
        [this.v[i], this.a[i]] = [g.v, g.a ?? 1];
        this.c.set(g.colour ? rgb(g.colour) : this.ink, i * 3);
        this.held[i] = g;
      }
    this.paint();
    this.off ??= every(this.move);
  }
  /** A breath over the lines. */
  blow(by = 6) {
    if (calm()) return;
    for (let i = 0; i < this.rows; i++) window.setTimeout(() => ((this.d[i] -= by * (0.6 + this.v[i])), (this.off ??= every(this.move))), i * (180 / this.rows));
  }
  private move = (now: number, dt: number) => {
    const t = now / 1000;
    let busy = this.live;
    const quiet = calm();
    const parts = dt > 0.02 ? 2 : 1;
    const h = dt / parts;
    const damp = 1.72 * Math.sqrt(this.stiff);
    for (let i = 0; i < this.rows; i++) {
      // The old goal holds until it is this line's turn.
      if (now - this.since >= i * this.step * 1000) this.held[i] = this.goal(i, this.rows, t);
      else busy = true;
      const g = this.held[i];
      const to = Math.max(0, Math.min(1, g.v || 0));
      const [bright, colour] = [g.a ?? 1, g.colour ? rgb(g.colour) : this.ink];
      if (quiet) {
        this.v[i] += (to - this.v[i]) * ease(dt, 5);
        this.d[i] = 0;
      } else
        for (let k = 0; k < parts; k++) {
          this.d[i] += (this.stiff * (to - this.v[i]) - damp * this.d[i]) * h;
          this.v[i] += this.d[i] * h;
        }
      this.a[i] += (bright - this.a[i]) * ease(dt, 11);
      let far = Math.abs(to - this.v[i]) * 20 + Math.abs(this.d[i]) + Math.abs(bright - this.a[i]) * 10;
      for (let k = 0; k < 3; k++) {
        const at = i * 3 + k;
        if (this.c[at] < 0) this.c[at] = colour[k];
        const by = colour[k] - this.c[at];
        this.c[at] += by * ease(dt, 7);
        far += Math.abs(by) / 60;
      }
      if (far > 0.02) busy = true;
    }
    const side = this.star ? 1 : 0;
    if (quiet) this.face = side;
    this.fast += (95 * (side - this.face) - 15.2 * this.fast) * Math.min(dt, 0.03);
    this.face += this.fast * Math.min(dt, 0.03);
    this.spins = this.turns && !quiet ? (this.spins + dt * 0.62) % 1 : this.spins > 0 ? Math.min(1, this.spins + dt * 1.6) % 1 : 0;
    if (Math.abs(side - this.face) + Math.abs(this.fast) > 0.01 || this.spins > 0) busy = true;
    this.paint();
    if (!busy) {
      this.off?.();
      this.off = null;
    }
  };
  private paint() {
    if (!this.canvas) return;
    const [n, s] = [this.rows, this.size];
    const c = fitted(this.canvas, s, s);
    const r = s / 2;
    const thick = this.own ? s * THICK : (s * 0.5) / n;
    const lit = this.own ? lightOf(c, s) : null;
    c.lineCap = "round";
    c.lineWidth = thick;
    const ink = this.ink.join(" ");
    const over = Math.abs(Math.cos(this.face * Math.PI) * Math.cos(this.spins * Math.PI));
    for (let i = 0; i < n; i++) {
      const y = this.own ? (i - (n - 1) / 2) * STEP * s : -r + ((i + 0.5) / n) * s;
      const wide = this.face < 0.5 ? Math.sqrt(r * r - (this.own ? 0.87 : 1) * y * y) - thick / 2 : (1 - Math.abs(y / r) ** 0.7) ** (1 / 0.7) * r;
      const half = Math.max(0, wide * over);
      const [a, b] = [r - half, r + half];
      const v = Math.max(0, Math.min(1, this.v[i]));
      c.strokeStyle = `rgb(${ink} / ${this.dark})`;
      c.beginPath();
      c.moveTo(a, r + y);
      c.lineTo(b, r + y);
      c.stroke();
      const there = this.a[i] * Math.min(1, v * 22);
      if (there < 0.005) continue;
      const at = i * 3;
      c.strokeStyle = lit ?? `rgb(${this.c[at] | 0} ${this.c[at + 1] | 0} ${this.c[at + 2] | 0} / ${there})`;
      c.globalAlpha = lit ? there : 1;
      c.beginPath();
      c.moveTo(a, r + y);
      c.lineTo(a + (b - a) * v + 0.01, r + y);
      c.stroke();
      c.globalAlpha = 1;
    }
  }
}

interface Props {
  size: number;
  rows?: number;
  goal: Goal;
  /** What the goal is made of. When it changes, the lines set off, one after the other. */
  of?: unknown;
  /** The goal is another one with every frame. */
  live?: boolean;
  /** The light comes in, line by line. */
  opens?: boolean;
  step?: number;
  stiff?: number;
  /** How much is seen of what is not lit. */
  dark?: number;
  /** On a piece of night of its own. */
  tile?: boolean;
  /** The app's icon, alive. */
  own?: boolean;
  /** A breath over it when the pointer comes. */
  blows?: boolean;
  /** It is the star of commands, and whether it turns. */
  star?: boolean;
  turns?: boolean;
}
export function Moon({ size, rows = 9, goal, of, live = false, opens = false, step = 0.03, stiff = 170, dark = 0.15, tile, own = false, blows, star = false, turns = false }: Props) {
  if (own) rows = 7;
  const inner = own ? size * 0.6 : tile ? size * 0.72 : size;
  const canvas = useRef<HTMLCanvasElement>(null);
  const kept = useRef<Art | null>(null);
  if (kept.current?.rows !== rows) kept.current = new Art(rows, inner, opens);
  const art = kept.current!;
  Object.assign(art, { goal, live, step, stiff, dark, star, turns, own });
  useLayoutEffect(() => {
    art.attach(canvas.current!, inner);
    return () => art.leave();
  }, [art, inner]);
  const first = useRef(true);
  const day = light.use();
  useEffect(() => {
    if (first.current) first.current = false;
    else art.wake();
  }, [of, live, art, day, star, turns]);
  const picture = <canvas ref={canvas} style={{ width: inner, height: inner }} />;
  useEffect(() => {
    if (!blows) return;
    const box = canvas.current!.closest<HTMLElement>("button, .title") ?? canvas.current!;
    const over = () => art.blow();
    box.addEventListener("pointerenter", over);
    return () => box.removeEventListener("pointerenter", over);
  }, [blows, art]);
  return (
    <span className={`moon${own ? " tile own" : tile ? " tile" : ""}`} style={{ width: size, height: size, "--r": `${size * 0.26}px` } as CSSProperties} aria-hidden="true">
      {picture}
    </span>
  );
}

// What it can do ----------------------------------------------------------------------------------------------

const wave = (() => {
  const table = Float32Array.from({ length: 256 }, (_, i) => {
    const x = Math.sin(i * 127.1 + 311.7) * 43758.5453;
    return x - Math.floor(x);
  });
  return (x: number) => {
    const i = Math.floor(x);
    const f = x - i;
    const k = f * f * (3 - 2 * f);
    return table[i & 255] * (1 - k) + table[(i + 1) & 255] * k;
  };
})();
/** It hears a voice: the louder, the fuller. */
export const listens =
  (level: () => number, colour?: string): Goal =>
  (i, n, t) => ({ v: 0.13 + Math.min(1, level() * 1.25) * (0.3 + 0.75 * wave(t * 4.6 + i * 0.83 + (i % 2) * 40)) * (1 - 0.12 * Math.abs((2 * i) / (n - 1) - 1)), colour });
/** A star that is told what to do keeps its points, and shines with the voice. */
export const shines =
  (level: () => number, colour?: string): Goal =>
  () => ({ v: 1, a: 0.6 + 0.4 * Math.min(1, level() * 1.3), colour });
/** Light goes through it again and again. */
export const writes =
  (colour?: string): Goal =>
  (i, n, t) => {
    const at = ((t * 1.35) % 1) * (n + 7) - 3.5;
    return { v: 1, a: 0.24 + 0.76 * Math.exp(-((i - at) ** 2) / 2.6), colour };
  };
/** Lit from above down to a part, 0 to 1. */
export const upTo =
  (part: number, colour?: string): Goal =>
  (i, n) => ({ v: Math.max(0, Math.min(1, part * n - i)), colour });
export const full =
  (colour?: string): Goal =>
  () => ({ v: 1, colour });
export const none: Goal = () => ({ v: 0, a: 0 });
/** It could go on at any moment. */
export const rests =
  (colour?: string): Goal =>
  (i, n) =>
    breathes(colour)(i, n, 0.7);
/** Somebody breathes. */
export const breathes =
  (colour?: string): Goal =>
  (i, n, t) => ({ v: 0.62 + 0.38 * Math.sin(t * 0.9 + (i / n) * 2.4) ** 2, colour });
