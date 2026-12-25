// The print of a recording: who speaks when, drawn as bars, with the text cursor where the sound
// is. On macOS a lens of glass runs along it; elsewhere the print itself swells under the pointer.
// All of it moves with every frame, so it lives outside React.

import { Lens } from "./lens";
import { isMac, still } from "./platform";
import { isDark, onPaint } from "./theme";
import { barsOf, drawBars, NOBODY, type Bar, type Spoken } from "./voices";

const LENS = { w: 68, h: 72 };
const PITCH = 5;
const HEIGHT = 36;
/** How much room the swelling takes. */
const SWOLLEN = 60;

export interface Recorded {
  lines: Spoken[];
  secs: number;
  levels: string;
  seed: number;
  /** How far it is written down, in seconds. What comes after it isn't known yet. */
  known: number;
}

interface Hands {
  time: () => number;
  playing: () => boolean;
  /** The user has chosen a moment. */
  choose: (secs: number) => void;
  /** What is under the lens now, and how far it is open (0 to 1). `x`: where, in the print. */
  tell: (secs: number, line: number | null, open: number, x: number) => void;
}

export class Print {
  /** The moment that is looked at, while the pointer is above the print. */
  look: number | null = null;
  /** What is held up against the rest: these lines, this voice, or the part that is on the screen. */
  lit: Set<number> | null = null;
  person: number | null = null;
  view: [number, number] | null = null;

  private of: Recorded = { lines: [], secs: 1, levels: "", seed: 1, known: 0 };
  private bars: Bar[] = [];
  private w = 0;
  private held = false;
  private peeking = 0;
  private at = { x: 0, v: 0, size: 0, w: 0 };
  private frame = 0;
  private last = 0;
  private canvas: HTMLCanvasElement;
  private beam: HTMLElement;
  private glass: HTMLElement | null;
  private lens: Lens | null = null;
  private fine = document.createElement("canvas");
  private seen = "";
  private stop: (() => void)[] = [];

  constructor(
    private box: HTMLElement,
    private hands: Hands,
  ) {
    this.canvas = box.querySelector("canvas.all")!;
    this.beam = box.querySelector(".beam")!;
    this.glass = box.querySelector(".lens");
    if (this.glass && isMac) {
      // One of its own each time: what a freed lens drew on can't be drawn on again.
      const canvas = document.createElement("canvas");
      this.glass.prepend(canvas);
      this.lens = new Lens(canvas, LENS.w, LENS.h);
    }
    const sized = new ResizeObserver(() => this.fit());
    sized.observe(box);
    const paint = onPaint(() => this.repaint());
    this.stop = [() => sized.disconnect(), paint, this.listen()];
  }

  free() {
    cancelAnimationFrame(this.frame);
    this.frame = -1;
    this.stop.forEach((f) => f());
    this.lens?.free();
    this.glass?.querySelector("canvas")?.remove();
  }

  show(of: Recorded) {
    const other = this.of.seed !== of.seed;
    this.of = { ...of, secs: Math.max(1, of.secs) };
    this.fit(other);
  }

  private fit(jump = true) {
    this.w = this.box.clientWidth;
    if (!this.w) return;
    const { lines, secs, levels, seed, known } = this.of;
    const bars = barsOf(lines, secs, Math.max(1, Math.floor((this.w + 2) / PITCH)), levels, seed);
    this.bars = known < secs - 1 ? bars.map((b) => (b.t > known ? { ...b, who: NOBODY, v: 0 } : b)) : bars;
    if (jump) this.at.x = this.xOf(this.hands.time());
    this.repaint();
  }

  private repaint() {
    this.seen = "";
    // The first picture doesn't wait for a frame: a window that is hidden doesn't get any.
    this.draw();
    this.wake();
  }

  private xOf(secs: number) {
    return (secs / this.of.secs) * this.w;
  }

  /** The keys and the pointer. */
  private listen(): () => void {
    const { box } = this;
    const time = (e: PointerEvent) => {
      const r = box.getBoundingClientRect();
      return Math.max(0, Math.min(1, (e.clientX - r.left) / r.width)) * this.of.secs;
    };
    const move = (e: PointerEvent) => {
      this.look = time(e);
      this.wake();
    };
    const down = (e: PointerEvent) => {
      if (e.button) return;
      box.setPointerCapture(e.pointerId);
      this.held = true;
      move(e);
    };
    const up = (e: PointerEvent) => {
      if (!this.held) return;
      this.held = false;
      if (e.type === "pointerup") this.hands.choose(time(e));
      this.wake();
    };
    const leave = () => {
      if (!this.held) this.look = null;
      this.wake();
    };
    const all = { pointermove: move, pointerdown: down, pointerup: up, pointercancel: up, pointerleave: leave };
    for (const [name, f] of Object.entries(all)) box.addEventListener(name, f as EventListener);
    return () => {
      for (const [name, f] of Object.entries(all)) box.removeEventListener(name, f as EventListener);
    };
  }

  /** Shows the place for a moment, when the keys have moved it. */
  peek() {
    this.peeking = performance.now() + 1400;
    this.wake();
  }

  wake() {
    if (!this.frame) this.frame = requestAnimationFrame((n) => this.run(n));
  }

  private run(now: number) {
    this.frame = 0;
    const dt = Math.min(0.05, this.last ? (now - this.last) / 1000 : 0.016);
    this.last = now;
    const playing = this.hands.playing();
    const open = this.look !== null || this.held || playing || this.peeking > now ? 1 : 0;
    const goal = this.xOf(this.look ?? this.hands.time());
    const l = this.at;
    if (still.matches) Object.assign(l, { x: goal, v: 0, size: open, w: 0 });
    else {
      // Two springs: where the lens is, and how large.
      const steps = 3;
      for (let i = 0; i < steps; i++) {
        const h = dt / steps;
        l.v += ((goal - l.x) * 420 - l.v * 34) * h;
        l.x += l.v * h;
        l.w += ((open - l.size) * 520 - l.w * 30) * h;
        l.size += l.w * h;
      }
    }
    this.draw();
    const busy = playing || Math.abs(goal - l.x) > 0.1 || Math.abs(l.v) > 1 || Math.abs(open - l.size) > 0.004 || Math.abs(l.w) > 0.02 || this.peeking > now;
    if (busy) this.wake();
    else this.last = 0;
  }

  /** How strongly a bar is shown. */
  private tone = (b: Bar): number => {
    if (this.lit) return b.line !== null && this.lit.has(b.line) ? 1 : 0.17;
    if (this.person !== null) return b.who === this.person ? 1 : 0.17;
    const now = this.hands.time();
    if (this.view && !this.hands.playing()) return b.t > this.view[0] && b.t < this.view[1] ? 1 : 0.3;
    return now > 0.05 && b.t > now ? 0.42 : 1;
  };

  private draw() {
    if (!this.w) return;
    const { at: l, w, canvas, beam } = this;
    const size = Math.max(0, l.size);
    const now = this.xOf(this.hands.time());
    if (isMac) {
      drawBars(canvas, this.bars, { w, h: HEIGHT, pitch: PITCH, thick: 3, tone: this.tone });
      Object.assign(canvas.style, { width: `${w}px`, height: `${HEIGHT}px` });
      beam.style.transform = `translateX(${now}px) scaleY(${1 - 0.25 * Math.min(1, size)})`;
      beam.style.opacity = String(this.look !== null && !this.held ? 1 : 1 - Math.min(1, size * 1.4));
      this.magnify(l.x, l.v, size);
    } else this.swell(l.x, now, size);
    this.tell(size);
  }

  /** Where there is no glass, the print itself swells under the pointer. */
  private swell(x0: number, now: number, size: number) {
    const { w, canvas } = this;
    const more = 1.7 * size;
    // How far a point moves away from the middle, and how much wider things are there.
    const warp = (x: number) => {
      const u = x - x0;
      const r = Math.min(86, (u < 0 ? x0 : w - x0) + 5);
      const k = Math.max(0, 1 - Math.abs(u) / r);
      return { x: x + more * u * k * k, wide: 1 + more * k * (3 * k - 2), k };
    };
    drawBars(canvas, this.bars, { w, h: SWOLLEN, pitch: PITCH, thick: 3, tone: this.tone, warp, tall: HEIGHT, grow: 0.62 * size });
    Object.assign(canvas.style, { width: `${w}px`, height: `${SWOLLEN}px`, top: `${(this.box.clientHeight - SWOLLEN) / 2}px` });
    this.beam.style.transform = `translateX(${warp(now).x}px)`;
  }

  /** The print as the lens shows it. */
  private magnify(x: number, speed: number, size: number) {
    if (!this.glass) return;
    // Liquid: it stretches in the direction in which it is pulled.
    const pull = Math.min(0.34, Math.abs(speed) * 0.00034);
    const s = 0.25 + 0.75 * size;
    this.glass.style.transform = `translate(${x - LENS.w / 2}px,-50%) scale(${s * (1 + pull)},${s * (1 - pull * 0.55)})`;
    this.glass.style.opacity = String(Math.min(1, size * 1.6));
    if (size <= 0.02 || !this.lens) return;
    const marked = this.lit !== null || this.person !== null;
    const key = [this.w, isDark(), this.person, this.lit && [...this.lit]].join();
    if (key !== this.seen) {
      this.seen = key;
      drawBars(this.fine, this.bars, { w: this.w, h: HEIGHT, pitch: PITCH, thick: 3, tone: marked ? this.tone : undefined, scale: 4 / (window.devicePixelRatio || 1) });
      this.lens.look(this.fine, this.w, HEIGHT);
    }
    this.lens.draw(x, isDark());
  }

  private tell(size: number) {
    const secs = this.look ?? this.hands.time();
    const { lines } = this.of;
    let line = lines.findIndex((l) => secs >= l.start - 0.05 && secs < l.end + 0.35);
    if (line < 0) {
      // Between two lines it is the one before.
      const next = lines.findIndex((l) => l.start > secs);
      line = next < 0 ? lines.length - 1 : next - 1;
    }
    this.hands.tell(secs, line >= 0 && lines[line].end > secs - 20 ? line : null, size, this.at.x);
  }
}
