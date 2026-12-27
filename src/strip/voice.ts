// What the light in the strip does, from the key to the text. It is told what happens (somebody talks, the words are
// there, they are typed) and moves by itself from one to the next.
//
// src-tauri/src/macos/overlay/voice.rs is the same for macOS. Whoever changes one changes both.

/** Lines of the moon. Each is two threads of the voice, one in front and one behind. */
export const N = 13;
/** How high the strip is, and how large the moon in it. */
export const H = 56;
export const R = 15.5;
const MID = H / 2;
/** Between two words. */
const SPACE = 4.7;
/** From the edge to the first letter, and from the last one to the moon. */
const PAD = 25;
const GAP = 11;
/** How wide it is while somebody talks. */
const WIDE = 316;
/** Where what there is to read begins. */
export const NOTE = MID + R + 12;
/** How far the voice goes in a second. */
const PACE = 104;
/** How often it is remembered what was heard, in a second. */
const KEPT = 120;
/** Seconds the light takes to go over it once, and seconds until all of it is letters. */
const PASS = 0.95;
const RUN = 0.3;
/** Seconds until the text is through the moon. */
export const LEAVES = 0.4;

export interface Heard {
  /** How loud, 0 to 1. */
  level: number;
  /** How much of it is a hiss, as in "s". */
  hiss: number;
}
/** A word: as it was said, and as it is typed. Nothing, when it is left out. `tight`: no space after it. */
export interface Word {
  said: string;
  typed: string;
  tight: boolean;
}
/** Where a word is in the sheet of letters: from left to right and the middle of its row, 0 to 1, and how wide it is. */
export interface Glyphs {
  u0: number;
  u1: number;
  v: number;
  w: number;
}
type Sheet = (word: string) => Glyphs;

/** Something that goes to where it should be like a thing with weight. */
export class Spring {
  v = 0;
  to: number;
  constructor(
    public x: number,
    public stiff: number,
    private damp: number,
  ) {
    this.to = x;
  }
  step(dt: number) {
    const n = Math.max(1, Math.ceil(dt / 0.006));
    const h = dt / n;
    for (let i = 0; i < n; i++) {
      this.v += (this.stiff * (this.to - this.x) - 2 * this.damp * Math.sqrt(this.stiff) * this.v) * h;
      this.x += this.v * h;
    }
    return this.x;
  }
  jump(x: number) {
    this.x = this.to = x;
    this.v = 0;
  }
}

const between = (x: number, a: number, b: number) => Math.max(a, Math.min(b, x));
export const soft = (x: number) => {
  const k = between(x, 0, 1);
  return k * k * (3 - 2 * k);
};
const mix = (a: number, b: number, k: number) => a + (b - a) * k;
const hump = (x: number, wide: number) => Math.exp(-((x / wide) ** 2));
const part = (x: number) => x - Math.floor(x);
/** How far to go towards a goal in `dt` seconds. The greater `k`, the quicker. */
const ease = (dt: number, k: number) => 1 - Math.exp(-dt * k);

interface Piece {
  said: Glyphs;
  typed: Glyphs | null;
  /** The same letters, so nothing has to turn into anything. */
  same: boolean;
  space: number;
  /** How wide it is, with the space after it. */
  w: Spring;
  /** From the one to the other. */
  turn: Spring;
}

/** listen: somebody talks. write: it is being written down. words: they are there. right: they are put right. goes: they
 *  go to where they are typed. done: the tick. note: something is said to whoever looks. */
export type Doing = "nothing" | "listen" | "write" | "words" | "right" | "goes" | "done" | "note";
/** What the moon looks like while something is said. `red`: a meeting is being recorded. */
export type Mood = "red" | "asks" | "fails" | "none" | "tick";
export type Hue = "white" | "blue" | "red";
export type Tone = [number, number, number];
/** The moon and the letters, the threads in front, and those behind. */
const TONES: Record<Hue, [Tone, Tone, Tone]> = {
  white: [[1, 1, 1], [1, 1, 1], [1, 1, 1]],
  blue: [[0.49, 0.67, 1], [0.7, 0.81, 1], [0.24, 0.49, 0.96]],
  red: [[1, 0.36, 0.34], [1, 0.62, 0.6], [0.9, 0.25, 0.24]],
};

/** A place along the voice or the text, as the graphics card gets it. */
export interface Column {
  /** From the middle of the strip, and along the text. */
  x: number;
  along: number;
  u: number;
  v: number;
  gone: number;
  /** How far it has become letters, 0 to 1. From 1 to 2 they fall flat. */
  set: number;
  level: number;
  hiss: number;
  bright: number;
}

/** Everything there is to draw at one moment. */
export interface Scene {
  t: number;
  /** The time of the threads. It can go slower. */
  flow: number;
  w: number;
  h: number;
  /** The moon: from the middle of the strip, how far each line is lit and how bright, how much is seen of what isn't
   *  lit, how far it is a tick, and how far it is broken. */
  moon: [number, number];
  lit: Float32Array;
  bright: Float32Array;
  dark: number;
  tick: number;
  broken: number;
  ink: Tone;
  near: Tone;
  far: Tone;
  loud: number;
  /** How much of what is far away goes into the dark, over how many px, and how far from the edge. */
  fade: Tone;
  /** How much thinner the voice is far from the moon, and how far that is. */
  deep: number;
  reach: number;
  /** How far the voice has come loose from the moon. */
  apart: number;
  /** The voice, or the words, each from its beginning to its end. */
  strips: Column[][];
}

export class Voice {
  t = 0;
  doing: Doing = "nothing";
  /** Less motion: things come and go in their place. */
  calm = false;
  /** Room for something on the left while somebody talks, and how wide the strip has to be for what stands there. */
  left = new Spring(0, 130, 1);
  need = 0;
  /** How much of the strip is there, 0 to 1. */
  born = new Spring(0, 420, 0.72);
  w = new Spring(H, 210, 0.86);
  h = new Spring(H, 260, 1);
  /** How far the middle of it is from its place. */
  x = new Spring(0, 190, 0.95);
  /** Seconds without a word. */
  silent = 9;
  /** 1: the moon is at the right end, 0: at the left one. */
  private seat = new Spring(1, 170, 0.95);
  private y = new Spring(42, 150, 0.74);
  private phase = new Spring(1, 26, 1);
  private tick = new Spring(0, 260, 1);
  /** Since when it is a tick. */
  private ticks: number | null = null;
  private broken = new Spring(0, 300, 0.5);
  private mood: Mood = "none";
  private loud = 0;
  private flow = 0;
  private quick = 1;
  private since = 0;
  /** When the voice began and ended. */
  private from: number | null = null;
  private till = 0;
  private level = new Spring(0, 1500, 0.9);
  private hiss = new Spring(0, 900, 1);
  /** What was heard, each with all that came before it: so a mean is quickly made. */
  private was = [0];
  private hissed = [0];
  private rest = 0;
  private last: Heard = { level: 0, hiss: 0 };
  private lit = new Float32Array(N).fill(1);
  private bright = new Float32Array(N).fill(1);
  private pieces: Piece[] = [];
  /** How much of the text has gone. */
  private pulled = 0;
  /** All of it went through the moon, so nothing of the voice is left. */
  private spent = false;
  private apart = 0;
  /** The voice goes as it is, without having been words: how long it is. */
  private bare: number | null = null;
  /** How much of the voice and the words is seen. When it is called off, they fade. */
  private seen = new Spring(1, 120, 1);
  private tones = TONES.white.map((c) => c.map((x) => new Spring(x, 120, 1)));

  /** `max`: how wide the strip may be. */
  constructor(public max: number) {}

  private set(d: Doing) {
    this.doing = d;
    this.since = this.t;
  }
  /** Seconds since it does what it does. */
  get own() {
    return this.t - this.since;
  }
  /** Whether there is something to be seen. */
  get there() {
    return this.born.to > 0 || this.born.x > 0.004;
  }
  /** Whether it is about to go. */
  get leaves() {
    return this.born.to === 0;
  }
  /** Whether there are words in it. */
  get spells() {
    return this.pieces.length > 0;
  }

  colour(h: Hue, now: boolean) {
    TONES[h].forEach((c, i) => c.forEach((x, k) => (now ? this.tones[i][k].jump(x) : (this.tones[i][k].to = x))));
  }

  private comes() {
    if (this.born.to === 1 && this.born.x > 0.5) return;
    this.born.to = 1;
    this.w.jump(H);
    this.h.jump(H);
    this.x.jump(0);
    this.y.jump(this.calm ? 0 : 42);
    this.y.to = 0;
    this.phase.jump(1);
    this.tick.jump(0);
    this.broken.jump(0);
    this.lit.fill(1);
    this.bright.fill(1);
  }
  private forget() {
    this.was = [0];
    this.hissed = [0];
    this.rest = 0;
  }

  /** The key was pressed. */
  begin(h: Hue) {
    const fresh = !this.there;
    this.comes();
    this.t = 0;
    this.ticks = null;
    this.x.to = 0;
    this.h.to = H;
    this.set("listen");
    this.colour(h, fresh);
    this.forget();
    this.from = null;
    this.silent = 9;
    this.pieces = [];
    this.pulled = 0;
    this.spent = false;
    this.bare = null;
    this.seen.jump(1);
    this.broken.to = 0;
    this.tick.to = 0;
    if (fresh) this.seat.jump(1);
    this.seat.to = 1;
  }

  /** Nobody talks any more. What was said is written down. Or it is written down once more, or there was nothing said. */
  write(h: Hue) {
    const fresh = !this.there;
    if (this.doing === "listen") this.till = this.t;
    else if (fresh || this.mood !== "fails") {
      this.forget();
      this.from = this.till = this.t;
      this.w.to = H;
    }
    this.comes();
    if (fresh) this.seat.jump(1);
    this.seat.to = 1;
    this.h.to = H;
    this.seen.to = 1;
    this.broken.to = 0;
    this.mood = "none";
    this.pieces = [];
    this.spent = false;
    this.bare = null;
    this.colour(h, fresh);
    this.set("write");
  }

  /** What was said. */
  words(all: Word[], sheet: Sheet) {
    this.pieces = all.map((x) => {
      const said = sheet(x.said);
      const space = x.tight ? 0 : SPACE;
      return { said, typed: said, same: true, space, w: new Spring(said.w + space, 260, 1), turn: new Spring(0, 520, 1) };
    });
    this.pulled = 0;
    this.set("words");
  }

  /** They are put right. */
  right(all: Word[], sheet: Sheet) {
    this.pieces.forEach((p, i) => {
      const x = all[i];
      if (!x) return;
      p.same = x.said === x.typed;
      p.typed = p.same ? p.said : x.typed ? sheet(x.typed) : null;
      p.turn.to = 1;
    });
    this.set("right");
  }

  go() {
    this.spent = true;
    this.pulled = 0;
    this.bare = this.pieces.length ? null : Math.max(0, this.w.x - MID - 15 - R - GAP);
    this.set("goes");
  }

  done() {
    // While the text runs through the moon, it is done when all of it is through.
    if (this.doing !== "done" && this.doing !== "goes") this.set("done");
  }

  /** Something to say: the moon goes to the left, and `wide` px of words come after it. `tall` is how high the strip has
   *  to be for them. */
  note(wide: number, tall: number, mood: Mood, h: Hue) {
    const fresh = !this.there;
    // What went through the moon is gone.
    if (this.doing === "goes" || this.doing === "done") this.pieces = [];
    this.comes();
    if (fresh) {
      this.seat.jump(0);
      this.h.jump(Math.max(tall, H));
    }
    this.seat.to = 0;
    this.mood = mood;
    this.colour(h, fresh);
    this.w.to = NOTE + wide;
    this.h.to = Math.max(tall, H);
    this.x.to = 0;
    this.seen.to = 0;
    this.broken.to = mood === "fails" ? 1 : 0;
    this.set("note");
  }

  /** It goes. */
  leave() {
    this.born.to = 0;
    this.born.v = 0;
    this.y.to = this.calm ? 0 : 30;
  }

  private get text() {
    const last = this.pieces[this.pieces.length - 1];
    return last ? this.pieces.reduce((n, p) => n + p.w.x, 0) - last.space : (this.bare ?? 0);
  }

  step(dt: number, now: Heard) {
    this.t += dt;
    const listens = this.doing === "listen";
    this.level.to = listens ? now.level : 0;
    // Quick to rise, and slower to fall, so that a word ends in a point and not in a wall.
    this.level.stiff = this.level.to > this.level.x ? 1500 : 380;
    this.hiss.to = listens ? now.hiss : 0;
    const l = Math.max(0, this.level.step(dt));
    const hiss = Math.max(0, this.hiss.step(dt));
    if (listens) {
      // As often as the screen draws, but kept in even steps.
      const n = Math.floor(this.rest + dt * KEPT);
      this.rest += dt * KEPT - n;
      for (let i = 1; i <= n; i++) {
        this.was.push(this.was[this.was.length - 1] + mix(this.last.level, l, i / n));
        this.hissed.push(this.hissed[this.hissed.length - 1] + mix(this.last.hiss, hiss, i / n));
      }
      if (this.from === null && l > 0.05) this.from = this.t;
    }
    this.last = { level: l, hiss };
    const heard = this.doing === "goes" ? 0.5 : l;
    this.loud += (heard - this.loud) * ease(dt, heard > this.loud ? 34 : 9);
    this.silent = l < 0.05 ? this.silent + dt : 0;
    // While it is written down, the threads hold their breath.
    const pace = this.calm ? 0.12 : this.doing === "write" ? 0.16 : this.doing === "goes" ? 3.4 : 1;
    this.quick += (pace - this.quick) * ease(dt, this.doing === "goes" ? 20 : 7);
    this.flow += dt * this.quick;
    for (const s of [this.left, this.x, this.h, this.born, this.y, this.seat, this.broken, this.seen]) s.step(dt);
    for (const c of this.tones) for (const s of c) s.step(dt);
    if (this.born.to === 0 && this.born.x < 0.004) {
      this.born.jump(0);
      this.doing = "nothing";
    }
    for (const p of this.pieces) {
      if (p.turn.x > (p.typed ? 0.4 : 0.72)) p.w.to = p.typed ? p.typed.w + p.space : 0;
      p.w.step(dt);
      if (p.w.to === 0 && p.w.x < 0.7 && p.turn.to > 0) p.w.jump(0);
      p.turn.step(dt);
    }
    // How wide the strip is.
    const long = this.text;
    if (this.doing === "listen") {
      const talks = this.from === null ? H : between(H + 20 + (this.t - this.from) * PACE * 1.12, H, WIDE);
      this.w.to = Math.min(this.max, Math.max(this.need, talks));
    } else if (this.doing === "words" || this.doing === "right") this.w.to = between(PAD + long + GAP + R + MID, H, this.max);
    else if (this.doing === "done") this.w.to = H;
    if (this.doing === "goes") {
      const k = between((this.own - 0.07) / (LEAVES - 0.07), 0, 1);
      const all = long + GAP + R + 4;
      this.pulled = all * k * k * (1.6 - 0.6 * k);
      const left = Math.max(0, all - this.pulled);
      // The moon stands still, the text runs through it.
      const at = this.x.x + this.moon;
      this.w.jump(Math.min(this.w.x, Math.max(H, PAD * soft(left / 60) + left + MID)));
      this.x.jump(at - this.moon);
      if (k >= 1) this.set("done");
    } else this.w.step(dt);
    const own = this.own;
    const d = this.doing;
    const ticks = (d === "done" && own > 0.07) || (d === "note" && this.mood === "tick");
    this.ticks = ticks ? (this.ticks ?? this.t) : null;
    this.tick.to = ticks ? 1 : 0;
    this.tick.step(dt);
    // The moon is full while it hears somebody, and wanes when it hears nothing.
    this.phase.to = d === "listen" && this.silent > 0.8 && this.t > 1.3 ? 0.56 : d === "note" && this.mood === "none" ? 0 : 1;
    this.phase.step(dt);
    const breathes = d === "note" && (this.mood === "red" || this.mood === "asks");
    const works = d === "write" || d === "words" || d === "right";
    if (d !== "note") this.apart += ((works ? 1 : 0) - this.apart) * ease(dt, 16);
    for (let i = 0; i < N; i++) {
      const goal = this.ticks !== null ? 1 - soft((this.t - this.ticks - i * 0.006) / 0.13) : this.phase.x * (breathes ? 0.6 + 0.4 * Math.sin(this.t * 1.1 + (i / N) * 2.2) ** 2 : 1);
      this.lit[i] += (goal - this.lit[i]) * ease(dt, breathes ? 9 : 60);
      // The light that went over the voice arrives.
      const to = works ? 0.4 + 0.6 * hump(part(own / PASS) * 1.5 - 1.14 - (i / (N - 1)) * 0.12, 0.11) : 1;
      this.bright[i] += (to - this.bright[i]) * ease(dt, 22);
    }
  }

  /** What was heard around a moment, as a mean over `wide` seconds to both sides. */
  private at(t: number, wide: number): Heard {
    const n = this.was.length - 1;
    // The newest moment is not whole yet. While somebody talks, the one before it counts.
    const mid = wide > 0 ? t * KEPT : Math.min(t * KEPT, n - 0.5);
    const x0 = between(mid - wide * KEPT - 0.5, 0, n);
    const x1 = between(mid + wide * KEPT + 0.5, 0, n);
    if (t < -wide || x1 - x0 < 0.001 || t * KEPT > n + 1) return { level: 0, hiss: 0 };
    const upTo = (a: number[], x: number) => {
      const i = Math.floor(x);
      return i >= n ? a[n] : mix(a[i], a[i + 1], x - i);
    };
    const all = 2 * wide * KEPT + 1;
    return {
      level: Math.min(1, ((upTo(this.was, x1) - upTo(this.was, x0)) / all) * (1 + Math.min(0.25, wide * 3))),
      hiss: ((upTo(this.hissed, x1) - upTo(this.hissed, x0)) / all) * (wide > 0 ? 0.5 : 1),
    };
  }

  /** Where the moon is, from the middle of the strip. */
  get moon() {
    return mix(-1, 1, this.seat.x) * (this.w.x / 2 - MID);
  }

  /** Everything there is to draw right now. */
  scene(): Scene {
    const own = this.own;
    const d = this.doing;
    const moon = this.moon;
    // From the moon to the other end.
    const from = R * 0.6;
    const long = Math.max(8, this.w.x - MID - 15);
    // While somebody talks, it runs. Then all of it comes together between the two ends.
    const live = d === "listen";
    const all = Math.max(0.4, this.till - (this.from ?? this.till) + 0.05);
    const near = R + GAP;
    const span = Math.max(60, long - near);
    const k = live ? 0 : soft(d === "write" ? own / (this.calm ? 0.01 : 0.5) : 1);
    const rate = live ? PACE : Math.exp(mix(Math.log(PACE), Math.log(Math.max(1, (span - 6) / all)), k));
    const text = this.text;
    // What was said, all of it between the two ends. It closes there, although somebody may have stopped in the middle
    // of a word.
    const whole = (dx: number): Heard => {
      const past = dx - mix(from, near, k);
      const h = this.at(this.till - past / rate, (3.6 / rate) * k);
      return { level: h.level * mix(1, soft(past / 30), d === "goes" ? 1 : this.apart), hiss: h.hiss };
    };
    const heard = (dx: number): Heard => {
      if (live) return this.at(this.t - Math.max(0, dx - from) / rate, 0);
      if (d === "goes") {
        const level = (0.3 + 0.12 * Math.sin(dx * 0.06 + own * 26)) * soft((near + text - this.pulled - dx) / 34);
        const was = this.bare !== null ? whole(dx + this.pulled).level : level;
        return { level: mix(was, level, soft(own / 0.2)), hiss: 0 };
      }
      return whole(dx);
    };
    // How bright each place is, 0 at the far end and 1 at the moon.
    const over = (at: number, p: number) => hump(p - (part(at / PASS) * 1.5 - 0.2), 0.13);
    const lights = (p: number): number => {
      if (d === "write") return mix(1, 0.34 + 0.86 * over(own, p), soft(own / 0.25));
      if (d === "words") return own < 0.75 ? 1 + 0.9 * hump(own - p * RUN - 0.3, 0.13) : mix(1, 0.6 + 0.55 * over(own - 0.75, p), soft((own - 0.75) / 0.25));
      return 1;
    };
    const dim = 1 - between(this.seen.x, 0, 1);
    const put = (dx: number, along: number, u: number, v: number, gone: number, set: number): Column => {
      const h = heard(dx);
      return { x: moon - dx, along, u, v, gone: 1 - (1 - gone) * (1 - dim) * soft(dx / 5), set, level: h.level, hiss: h.hiss, bright: lights(1 - (dx - near) / span) };
    };
    const sets = (dx: number): number => {
      if (d === "listen" || d === "write" || d === "done") return 0;
      if (d === "words") return this.calm ? soft(own / 0.25) : soft((own - (1 - (dx - near) / span) * RUN) / 0.26);
      // From the moon on they are threads again.
      if (d === "goes") return this.calm ? 1 : 1 - soft((own - (Math.max(0, dx - near) / span) * 0.17) / 0.17);
      return 1;
    };
    const strips: Column[][] = [];
    /** `n` places in even steps. */
    const line = (n: number, each: (i: number) => Column) => strips.push(Array.from({ length: n + 1 }, (_, i) => each(i)));
    // The voice itself, as far as there are no letters.
    const begins = this.pieces.length ? near + text : 0;
    if (dim < 0.99 && !this.spent && (live || d === "write" || (d === "note" && !this.pieces.length) || (d === "words" && begins < long))) {
      const n = Math.max(2, Math.ceil((long - begins) / 2.4));
      line(n, (i) => {
        const dx = begins + ((long - begins) * i) / n;
        // What is longer than the words closes like them, and is gone.
        const set = sets(dx);
        return put(dx, -dx, 0, 0, set, set);
      });
    }
    if (d === "goes" && !this.calm) {
      // Between the moon and the text it is a ribbon already.
      const to = Math.max(0, near - this.pulled);
      if (this.bare !== null) {
        const rest = near + this.bare - this.pulled;
        const n = Math.max(2, Math.ceil(rest / 3));
        if (rest > 1) line(n, (i) => put((rest * i) / n, (-rest * i) / n - this.pulled, 0, 0, 0, 0));
      } else if (to > 1) {
        const last = this.pieces.length ? sets(to) : 0;
        line(15, (i) => put((to * i) / 15, (-to * i) / 15, 0, 0, 1 - soft(own / 0.1), last * soft(((to * i) / 15 - 8) / Math.max(1, to - 8))));
      }
    }
    // The words, from the last to the first.
    if (dim < 0.99 && d !== "done") {
      let dx = near - this.pulled;
      const fades = d === "goes" && this.calm ? soft(own / 0.2) : 0;
      for (let i = this.pieces.length - 1; i >= 0; i--) {
        const p = this.pieces[i];
        const at = dx;
        const wide = p.w.x - (i === this.pieces.length - 1 ? p.space : 0);
        dx += wide;
        if (at >= long + 40 || at + wide <= -10 || wide <= 0.05) continue;
        const turn = p.turn.x;
        const both: [Glyphs, number][] = p.same ? [[p.said, 0]] : p.typed ? [[p.said, turn], [p.typed, 1 - turn]] : [[p.said, soft((turn - 0.5) / 0.48)]];
        // Where a word was left out, there is still room between the others. The threads run on through it, without
        // letters.
        const empty = d === "goes" && !p.typed;
        for (const [g, gone] of both) {
          if (gone > 0.995 && !empty) continue;
          const step = (g.u1 - g.u0) / Math.max(0.1, g.w);
          // The space behind it belongs to it, so that the threads never break.
          const n = Math.max(2, Math.ceil(wide / 3));
          line(n, (j) => {
            const px = (wide * j) / n;
            const here = at + wide - px;
            const set = sets(here);
            if (empty) return put(here, -here - this.pulled, g.u0 - step * 3, g.v, fades, set);
            return put(here, -here - this.pulled, g.u0 + step * px, g.v, Math.max(gone, fades), p.typed ? set : set * (1 + between(turn, 0, 1)));
          });
        }
      }
    }

    const fuller = this.pieces.length ? soft((near + text - this.pulled - (this.w.x - MID - PAD) - 2) / 24) : 0;
    const early = live || d === "write" || (d === "note" && !this.pieces.length);
    const [ink, a, b] = this.tones.map((c) => c.map((s) => s.x) as Tone);
    // The time has its place as soon as there is room for it.
    const left = this.left.x * soft((this.w.x - 120) / 70);
    const dusk = between((this.w.x - left - H) * 0.55, 24, 104);
    return {
      t: this.t,
      flow: this.flow,
      w: this.w.x,
      h: this.h.x,
      moon: [moon, this.y.x],
      lit: this.lit,
      bright: this.bright,
      dark: 0.13 * (1 - soft(this.tick.x * 3)),
      tick: between(this.tick.x, 0, 1),
      broken: this.broken.x,
      ink,
      near: a,
      far: b,
      loud: this.loud,
      fade: early ? [1, mix(dusk, 12, k), mix(14 + left, 14, k)] : [fuller, 66, 14],
      deep: live ? 0.35 : mix(0.35, 0.1, k),
      reach: long,
      apart: this.apart,
      strips,
    };
  }
}
