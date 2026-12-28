// The text on its way to where it is typed, as a Mac shows it (there it is native: src-tauri/src/macos/overlay). The
// threads of the voice leave the strip in a wide turn, come to the cursor from the left, as somebody writes, and run along
// the lines of the text.

import { soft } from "./voice";

interface Spot {
  x: number;
  y: number;
}
export interface Way {
  /** Where the moon is right now. All places are on the screen. */
  from: () => Spot;
  /** The cursor, or the first line of what is selected. */
  to: DOMRect;
  /** The lines of the text, as soon as it is there. */
  lines: () => DOMRect[];
  /** It is a command, and what it flies over is dark. */
  blue: boolean;
  dark: boolean;
}
const THREADS = 13;
/** Seconds until the first one is there, and until the last one leaves. */
const COMES = 0.38;
const LATER = 0.34;
/** How quick they are when they reach the text, px in a second. */
const PACE = 1700;
/** Seconds after it began until the text can be there. */
export const LANDS = COMES;
const STEPS = 72;

export class Flight {
  private canvas = document.createElement("canvas");
  private pen: CanvasRenderingContext2D;
  private t = 0;
  private at: DOMRect;
  private lines: DOMRect[] = [];
  private near: string;
  private far: string;
  /** When the text was there. */
  private there = -1;

  /** It lies over everything in `over`, and is only there while something flies. */
  constructor(
    private way: Way,
    over: HTMLElement,
  ) {
    this.at = over.getBoundingClientRect();
    const dpr = Math.min(2, devicePixelRatio || 1);
    const c = this.canvas;
    c.width = Math.round(this.at.width * dpr);
    c.height = Math.round(this.at.height * dpr);
    c.style.cssText = "position:absolute;inset:0;width:100%;height:100%;z-index:9;pointer-events:none";
    this.pen = c.getContext("2d")!;
    this.pen.scale(dpr, dpr);
    this.near = way.dark ? (way.blue ? "184 208 255" : "255 255 255") : way.blue ? "30 98 214" : "20 20 20";
    this.far = way.dark ? (way.blue ? "96 150 255" : "170 170 170") : way.blue ? "96 150 255" : "120 120 120";
    over.append(c);
  }
  get landed() {
    return this.t >= LANDS;
  }
  /** The text is there. */
  lands() {
    this.there = this.t;
    this.lines = this.way.lines().slice(0, 6);
  }
  end() {
    this.canvas.remove();
  }
  /** Whether there is still something to be seen. */
  step(dt: number): boolean {
    this.t += dt;
    const { pen: c, way, t } = this;
    c.clearRect(0, 0, this.at.width, this.at.height);
    c.save();
    c.translate(-this.at.left, -this.at.top);
    c.globalCompositeOperation = way.dark ? "lighter" : "source-over";
    c.lineJoin = "round";
    const a = way.from();
    const b = way.to;
    // Where the small letters are, not the middle of the line.
    const [bx, by] = [b.left, (b.top + b.bottom) / 2 + 1.5];
    // Out of the moon to the right, as they ran into it, and then to the cursor from the left.
    const up = Math.sign(a.y - by) || 1;
    const [w, h] = [Math.abs(a.x - bx), Math.abs(a.y - by)];
    const p1 = { x: Math.min(this.at.right - 10, a.x + 60 + Math.min(150, w * 0.28)), y: a.y - up * h * 0.24 };
    const p2 = { x: Math.max(this.at.left - 30, bx - Math.min(190, 40 + w * 0.3)), y: by + up * h * 0.1 };
    const points: { x: number; y: number; far: number }[] = [];
    let far = 0;
    for (let i = 0; i <= STEPS; i++) {
      const s = i / STEPS;
      const m = 1 - s;
      const [k0, k1, k2, k3] = [m * m * m, 3 * m * m * s, 3 * m * s * s, s * s * s];
      const p = { x: k0 * a.x + k1 * p1.x + k2 * p2.x + k3 * bx, y: k0 * a.y + k1 * p1.y + k2 * p2.y + k3 * by, far: 0 };
      if (i) far += Math.hypot(p.x - points[i - 1].x, p.y - points[i - 1].y);
      p.far = far;
      points.push(p);
    }
    const long = far;
    // Then along the first line.
    const line = this.lines[0]?.width ?? 420;
    // How far they are after some time: quicker and quicker, and on with the same pace where the text is.
    const k = (PACE * COMES) / long;
    const gone = (own: number) => {
      const x = own / COMES;
      if (x <= 0) return 0;
      if (x >= 1) return long + (own - COMES) * PACE;
      return long * ((x * x * x - 2 * x * x + x) * 0.45 + (3 - 2 * x) * x * x + (x * x * x - x * x) * k);
    };
    const place = (d: number) => {
      if (d >= long) return { x: bx + d - long, y: by, nx: 0, ny: 1, s: 1 };
      let i = 1;
      while (points[i].far < d) i++;
      const [p, q] = [points[i - 1], points[i]];
      const m = (d - p.far) / Math.max(1e-6, q.far - p.far);
      const [o, r] = [points[Math.max(0, i - 2)], points[Math.min(STEPS, i + 1)]];
      const [dx, dy] = [(q.x - o.x) * (1 - m) + (r.x - p.x) * m, (q.y - o.y) * (1 - m) + (r.y - p.y) * m];
      const n = Math.hypot(dx, dy) || 1;
      return { x: p.x + (q.x - p.x) * m, y: p.y + (q.y - p.y) * m, nx: -dy / n, ny: dx / n, s: d / long };
    };
    const most = long + line;
    for (let i = 0; i < THREADS * 2; i++) {
      // As in the voice: one half of them is in front, the other behind.
      const back = i >= THREADS;
      const row = (((i % THREADS) + 0.5) / THREADS) * 2 - 1;
      // Few of them run on through the text.
      const runs = !back && i % 3 === 0;
      const late = 0.045 * Math.abs(Math.sin(i * 2.3));
      const head = Math.min(runs ? most : long + 26, gone(t - late));
      const tail = gone(t - LATER - 0.05 * Math.abs(Math.sin(i * 1.7 + 1)));
      if (head <= 0 || tail >= head) continue;
      let was: Spot | null = null;
      // Pieces that look the same are one line, so that no joints are seen.
      let look = "";
      for (let d = tail; ; ) {
        const p = place(d);
        // Finer where it turns.
        const each = (p.s > 0.62 || p.s < 0.34) && p.s < 1 ? 4 : 9;
        // As wide as the moon, then a bundle that turns once, and as high as the letters in the end.
        const wide = 15 * (1 - soft(p.s * 2.4)) + 10.5 * soft(p.s * 2.4) * (1 - soft((p.s - 0.62) / 0.38)) + 6.4 * soft((p.s - 0.62) / 0.38);
        const still = soft(p.s * 5) * (1 - soft((p.s - 0.7) / 0.3));
        const turn = still * (2.1 * Math.sin(p.s * 7 - t * 7) + 0.6 * Math.sin(p.s * 15 - t * 11));
        const angle = (back ? Math.PI - Math.asin(row) : Math.asin(row)) + turn;
        const o = wide * Math.sin(angle);
        const at = { x: p.x + p.nx * o, y: p.y + p.ny * o };
        if (was) {
          const front = soft((Math.cos(angle) + 1) / 2);
          // Brightest where it is new. In the text it goes out.
          const age = soft((d - tail) / Math.max(30, (head - tail) * 0.8));
          const out = d > long ? 1 - soft((d - long) / line) : 1;
          const see = (0.1 + 0.72 * front) * (0.3 + 0.7 * age) * soft((d - 9) / 26) * (d > long ? (runs ? 0.7 * out : 1 - (d - long) / 26) : back ? 1 - soft((p.s - 0.75) / 0.2) : 1);
          const now = see > 0.01 ? `rgb(${front > 0.42 ? this.near : this.far} / ${(Math.ceil(see * 26) / 26).toFixed(3)})` : "";
          if (now !== look) {
            if (look) c.stroke();
            if (now) {
              c.strokeStyle = now;
              c.lineWidth = 0.6 + 0.5 * front;
              c.beginPath();
              c.moveTo(was.x, was.y);
            }
            look = now;
          }
          if (now) c.lineTo(at.x, at.y);
        }
        was = at;
        if (d >= head) break;
        d = Math.min(head, d + each);
      }
      if (look) c.stroke();
    }
    // The lines below the first one
    if (this.there >= 0) {
      const own = t - this.there;
      for (let n = 1; n < this.lines.length; n++) {
        const l = this.lines[n];
        for (let i = 0; i < 7; i++) {
          const late = n * 0.07 + 0.04 * Math.abs(Math.sin(i * 1.9 + n));
          const x1 = Math.min(l.width, (own - late) * PACE * 1.1);
          const x0 = Math.min(l.width, (own - late - 0.14) * PACE * 1.1);
          if (x1 <= 0 || x0 >= l.width) continue;
          const y = l.top + l.height / 2 + ((i + 0.5) / 7 - 0.5) * 13;
          const g = c.createLinearGradient(l.left + Math.max(0, x0), 0, l.left + x1, 0);
          const see = 0.55 * (1 - soft(x1 / Math.max(260, l.width) - 0.1));
          g.addColorStop(0, `rgb(${this.far} / 0)`);
          g.addColorStop(1, `rgb(${i % 3 ? this.near : this.far} / ${see.toFixed(3)})`);
          c.strokeStyle = g;
          c.lineWidth = 0.9;
          c.beginPath();
          c.moveTo(l.left + Math.max(0, x0), y);
          c.lineTo(l.left + x1, y);
          c.stroke();
        }
      }
    }
    c.restore();
    return t < COMES + LATER + 0.05 + line / PACE + 0.1;
  }
}
