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
/** Between two words, and between two words of a long text, which is written smaller, over several lines. */
const SPACE = 4.7;
const SPACE_SMALL = 3.9;
/** How far one of these lines is from the next, how many of them there are to see, and what is above and below them. */
const PITCH = 20;
const LINES = 4;
const OVER = 15;
/** More of them are never written. Nobody could read them in that time. */
const MOST = 12;
/** How high the line is that can stand under the words. */
const UNDER = 18;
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
/** Seconds the light takes to go over it once. Seconds until all of it is letters, and until one of them is one: when
 *  there is time, and when the text is typed already. */
const PASS = 0.95;
const RUN = [0.3, 0.16] as const;
const CLOSES = [0.26, 0.2] as const;
/** Seconds until the text is through the moon. */
export const LEAVES = 0.4;
/** How many lines of a long text the light reads in a second. */
const READS = 3.4;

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
/** Who writes the letters. `wide` only says how much room a word needs. */
export interface Sheet {
  wide(word: string, small: boolean): number;
  word(word: string, small: boolean): Glyphs;
}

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
/** How high line `i` of the moon is, from -1 to 1. */
function row(i: number) {
  return ((i + 0.5) / N) * 2 - 1;
}
/** How far to go towards a goal in `dt` seconds. The greater `k`, the quicker. */
const ease = (dt: number, k: number) => 1 - Math.exp(-dt * k);

/** How far each line of the moon goes to both sides, and of the star it turns into when it is told what to do. */
const MOON = Float32Array.from({ length: N }, (_, i) => Math.sqrt(1 - row(i) ** 2) * R - 0.6);
const STAR = Float32Array.from({ length: N }, (_, i) => (1 - Math.abs(row(i)) ** 0.7) ** (1 / 0.7) * R * 1.08);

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
  /** The line it stands in. */
  line: number;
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
  blue: [[0.6, 0.75, 1], [0.76, 0.85, 1], [0.3, 0.52, 0.96]],
  red: [[1, 0.36, 0.34], [1, 0.62, 0.6], [0.9, 0.25, 0.24]],
};

/** A place along the voice or the text, as the graphics card gets it. */
export interface Column {
  /** From the middle of the strip, and along the text. */
  x: number;
  y: number;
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
  /** How far each line of it goes to both sides, and how far it is a star. */
  arms: Float32Array;
  star: number;
  /** How large the two small stars beside it are, 0 to 1. */
  sparks: [number, number];
  lit: Float32Array;
  bright: Float32Array;
  dark: number;
  tick: number;
  broken: number;
  ink: Tone;
  near: Tone;
  far: Tone;
  loud: number;
  /** The light a star throws on the glass: how much there is all the time, how far from it the wave is that runs out
   *  now, and how strong that is. */
  aura: Tone;
  /** The words stand in several lines, and how much less room there is for the voice in one of them. */
  small: boolean;
  slim: number;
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
  /** It turns over: from the moon to the star, and back. */
  private face = new Spring(0, 95, 0.78);
  private arms = MOON.slice();
  /** How far the star has turned while it works. */
  private spins = 0;
  /** Since when a wave of light runs out of it, and how strong that is. */
  private wave = 9;
  private strong = 0;
  private aura = new Spring(0, 60, 1);
  private loud = 0;
  private flow = 0;
  private quick = 1;
  private since = 0;
  /** When the voice began, when it was heard last, and when nobody listened any more. */
  private from: number | null = null;
  private till = 0;
  private stopped = 0;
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
  /** A long text is written smaller, in several lines. They come out of the one the voice was. */
  private small = false;
  private lines = 1;
  private open = new Spring(0, 230, 0.92);
  /** Which of them is the first to be seen, and since when they are read. */
  private first = new Spring(0, 60, 1);
  private read = 0;
  /** There is something to read under the words, and that is how wide it is. */
  under = new Spring(0, 230, 0.92);
  room = 0;
  /** The text is typed already, so the letters are quick. */
  private hurry: 0 | 1 = 0;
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
  /** Whether it is a star, or about to be. */
  get star() {
    return this.face.to > 0;
  }
  /** Whether somebody has said something. */
  get heard() {
    return this.from !== null;
  }
  /** How far the words stay away from the moon. A star has longer points. */
  private get gap() {
    return GAP + 5 * between(this.aura.x, 0, 1);
  }
  /** Where the words begin, from the left end of the strip. */
  get begins() {
    return this.w.x - MID - R - this.gap - this.text;
  }
  /** How far the line under the words is from the middle, y down. */
  get below() {
    return (this.shown * PITCH) / 2 + 1;
  }
  /** Whether there are words in it. */
  get spells() {
    return this.pieces.length > 0;
  }

  /** Blue is the star. */
  colour(h: Hue, now: boolean) {
    TONES[h].forEach((c, i) => c.forEach((x, k) => (now ? this.tones[i][k].jump(x) : (this.tones[i][k].to = x))));
    this.turns(h === "blue", now);
  }

  /** It is told what to do, so it is a star. Or it writes down what it hears, and is the moon. */
  private turns(star: boolean, now: boolean) {
    if (star && !this.star && !this.calm) this.waves(1);
    this.face.to = this.aura.to = star ? 1 : 0;
    if (!now && !this.calm) return;
    this.face.jump(this.face.to);
    this.aura.jump(this.aura.to);
  }
  private waves(strong: number) {
    this.wave = 0;
    this.strong = strong;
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
    this.face.jump(0);
    this.aura.jump(0);
    this.wave = 9;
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
    this.single();
    this.seen.jump(1);
    this.broken.to = 0;
    this.tick.to = 0;
    if (fresh) this.seat.jump(1);
    this.seat.to = 1;
  }

  /** Nobody talks any more. What was said is written down. Or it is written down once more, or there was nothing said. */
  write(h: Hue) {
    const fresh = !this.there;
    if (this.doing === "listen") this.stopped = this.t;
    else if (fresh || this.mood !== "fails") {
      this.forget();
      this.from = this.till = this.stopped = this.t;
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
    this.single();
    this.colour(h, fresh);
    this.set("write");
  }

  private single() {
    this.small = false;
    this.lines = 1;
    this.open.jump(0);
    this.first.jump(0);
    this.under.to = this.room = 0;
  }
  /** How many lines there are to see. */
  private get shown() {
    return Math.min(this.lines, this.under.to > 0 ? LINES - 1 : LINES);
  }

  /** Whether it is short enough for one line. */
  fits(all: Word[], sheet: Sheet) {
    const room = this.max - PAD - this.gap - R - MID;
    let long = 0;
    return all.every((x) => (long += sheet.wide(x.said, false) + (x.tight ? 0 : SPACE)) - SPACE <= room);
  }

  /** What was said. If it is typed already, it is `quick`. */
  words(all: Word[], sheet: Sheet, quick: boolean) {
    const small = !this.fits(all, sheet);
    // What is put right is hardly ever longer, but it can be.
    let room = (this.max - PAD - this.gap - R - MID) * 0.97;
    if (small) {
      // Two lines are about as long as each other, so that no word stands alone.
      let long = 0;
      if (all.every((x) => (long += sheet.wide(x.said, true) + (x.tight ? 0 : SPACE_SMALL)) < room * 1.8)) room = Math.min(room, long * 0.54 + 24);
    }
    let [line, at] = [0, 0];
    this.pieces = [];
    for (const x of all) {
      const wide = sheet.wide(x.said, small);
      const space = x.tight ? 0 : small ? SPACE_SMALL : SPACE;
      if (small && at > 0 && at + wide > room) [line, at] = [line + 1, 0];
      if (line === MOST) break;
      at += wide + space;
      const said = sheet.word(x.said, small);
      this.pieces.push({ said, typed: said, same: true, space, w: new Spring(wide + space, 260, 1), turn: new Spring(0, 520, 1), line });
    }
    this.single();
    if (small) {
      this.small = true;
      this.lines = Math.min(line + 1, MOST);
      this.open.to = 1;
    }
    this.hurry = quick ? 1 : 0;
    this.pulled = 0;
    this.read = this.t + 0.7;
    this.set("words");
  }

  /** They are put right. */
  right(all: Word[], sheet: Sheet) {
    this.pieces.forEach((p, i) => {
      const x = all[i];
      if (!x) return;
      p.same = x.said === x.typed;
      p.typed = p.same ? p.said : x.typed ? sheet.word(x.typed, this.small) : null;
      p.turn.to = 1;
    });
    this.set("right");
  }

  go() {
    this.spent = true;
    this.pulled = 0;
    this.bare = this.pieces.length ? null : Math.max(0, this.w.x - MID - 15 - R - this.gap);
    this.under.to = 0;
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

  /** How long each line is. */
  private get long() {
    const long = new Array<number>(this.lines).fill(0);
    this.pieces.forEach((p, i) => (long[p.line] += p.w.x - (this.pieces[i + 1]?.line === p.line ? 0 : p.space)));
    return long;
  }
  private get text() {
    return this.pieces.length ? Math.max(...this.long, this.room) : (this.bare ?? 0);
  }
  /** At which line the light is while it reads. It begins again after the last. */
  private get reading() {
    const at = Math.max(0, this.t - this.read) * READS;
    // Of a text that is longer than what is to be seen, only the end is read again.
    const [last, again] = [this.lines + 0.6, this.shown + 1];
    return at < last ? at - 0.3 : last - again + ((at - last) % again) - 0.3;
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
      if (l > 0.05) this.till = this.t + 0.1;
    }
    this.last = { level: l, hiss };
    const heard = this.doing === "goes" ? 0.5 : l;
    this.loud += (heard - this.loud) * ease(dt, heard > this.loud ? 34 : 9);
    this.silent = l < 0.05 ? this.silent + dt : 0;
    // While it is written down, the threads hold their breath.
    const pace = this.calm ? 0.12 : this.doing === "write" ? 0.16 : this.doing === "goes" ? 3.4 : 1;
    this.quick += (pace - this.quick) * ease(dt, this.doing === "goes" ? 20 : 7);
    this.flow += dt * this.quick;
    const spelt = this.doing === "words" || this.doing === "right";
    const works = spelt || this.doing === "write";
    if (spelt) {
      this.first.to = Math.max(this.first.to, between(this.reading - 1.7, 0, this.lines - this.shown));
      this.h.to = Math.max(H, (this.lines > 1 ? this.shown * PITCH + OVER * 2 : 0) + (this.under.to > 0 ? UNDER : 0));
    }
    // While it works out what to do, it turns, and one wave of light follows the other.
    const turns = this.star && works && !this.calm;
    this.wave += dt;
    if (turns && this.wave > 1.15) this.waves(0.8);
    this.spins = turns ? part(this.spins + dt * 0.62) : this.spins > 0 ? Math.min(1, this.spins + dt * 1.6) % 1 : 0;
    for (const s of [this.left, this.x, this.h, this.born, this.y, this.seat, this.broken, this.seen, this.face, this.aura, this.open, this.first, this.under]) s.step(dt);
    const over = Math.abs(Math.cos(this.face.x * Math.PI) * Math.cos(this.spins * Math.PI));
    const shape = this.face.x < 0.5 ? MOON : STAR;
    const beats = shape === STAR ? 1 + 0.14 * this.loud : 1;
    for (let i = 0; i < N; i++) this.arms[i] = Math.max(0.02, shape[i] * over * beats);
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
    } else if (this.doing === "words" || this.doing === "right") this.w.to = between(PAD + long + this.gap + R + MID, H, this.max);
    else if (this.doing === "done") this.w.to = H;
    if (this.doing === "goes") {
      const k = between((this.own - 0.07) / (LEAVES - 0.07), 0, 1);
      const all = long + this.gap + R + 4;
      this.pulled = all * k * k * (1.6 - 0.6 * k);
      const left = Math.max(0, all - this.pulled);
      // The moon stands still, the text runs through it.
      const at = this.x.x + this.moon;
      this.w.jump(Math.min(this.w.x, Math.max(H, PAD * soft(left / 60) + left + MID)));
      this.x.jump(at - this.moon);
      // Several lines run into it one beside the other, and only then there is no need for the room.
      if (this.own > 0.13) this.h.to = H;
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
    // The voice comes out of the lines of the moon. A star keeps its points, and the voice stands beside it.
    if (d !== "note") this.apart += ((works || this.star ? 1 : 0) - this.apart) * ease(dt, 16);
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

  /** How large one of the small stars is. They twinkle, the one after the other. */
  private spark(after: number) {
    const there = soft((this.face.x - 0.7) * 3.4) * (1 - soft(this.tick.x * 3));
    if (this.calm) return there;
    const at = part(this.t * 0.42 + after);
    return there * between(0.62 + 0.38 * Math.sin(at * Math.PI * 2) - 0.9 * hump(at - 0.75, 0.09), 0, 1);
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
    const till = Math.min(this.till, this.stopped);
    const all = Math.max(0.4, till - (this.from ?? till) + 0.05);
    const near = R + this.gap;
    const span = Math.max(60, long - near);
    const k = live ? 0 : soft(d === "write" ? own / (this.calm ? 0.01 : 0.5) : 1);
    const rate = live ? PACE : Math.exp(mix(Math.log(PACE), Math.log(Math.max(1, (span - 6) / all)), k));
    const text = this.text;
    const { small } = this;
    // What was said, all of it between the two ends, but not the silence after it. It closes there, although somebody may
    // have stopped in the middle of a word.
    const whole = (dx: number): Heard => {
      const past = dx - mix(from, near, k);
      const h = this.at(mix(this.stopped, till, k) - past / rate, (3.6 / rate) * k);
      return { level: h.level * mix(1, soft(past / 30), d === "goes" ? 1 : this.apart), hiss: h.hiss };
    };
    const heard = (dx: number): Heard => {
      if (live) {
        const h = this.at(this.t - Math.max(0, dx - from) / rate, 0);
        return { level: h.level * mix(1, soft((dx - R * 1.45) / 34), this.apart), hiss: h.hiss };
      }
      if (d === "goes") {
        const level = (0.3 + 0.12 * Math.sin(dx * 0.06 + own * 26)) * soft((near + text - this.pulled - dx) / 34);
        const was = this.bare !== null ? whole(dx + this.pulled).level : level;
        return { level: mix(was, level, soft(own / 0.2)), hiss: 0 };
      }
      return whole(dx);
    };
    /** The same for a line of words that ends at `head`. What runs to the moon closes there. Of several lines, each is
     *  what was said while it was spoken. */
    const lined = (n: number, dx: number, head: number): Heard => {
      if (d === "goes" || !small) {
        const h = heard(dx);
        return { level: h.level * mix(soft((dx - head) / 26), 1, soft((R + 12 - head) / 20)), hiss: 0 };
      }
      const p = 1 - (dx - near) / Math.max(1, text);
      const h = this.at(till - all * (1 - (n + p) / this.lines), 0.05);
      return { level: h.level * soft(p / 0.05) * soft((dx - head) / 26), hiss: 0 };
    };
    // How bright each place is, 0 at the far end and 1 at the moon.
    const over = (at: number, p: number) => hump(p - (part(at / PASS) * 1.5 - 0.2), 0.13);
    const lights = (p: number): number => {
      if (d === "write") return mix(1, 0.34 + 0.86 * over(own, p), soft(own / 0.25));
      if (d === "words") return own < 0.75 ? 1 + 0.9 * hump(own - p * RUN[this.hurry] - CLOSES[this.hurry] - 0.04, 0.13) : mix(1, 0.6 + 0.55 * over(own - 0.75, p), soft((own - 0.75) / 0.25));
      return 1;
    };
    const dim = 1 - between(this.seen.x, 0, 1);
    const put = (dx: number, along: number, u: number, v: number, gone: number, set: number, y = 0, bright = lights(1 - (dx - near) / span), h = heard(dx)): Column => ({
      x: moon - dx,
      y,
      along,
      u,
      v,
      gone: 1 - (1 - gone) * (1 - dim) * soft(dx / 5),
      set,
      level: h.level,
      hiss: h.hiss,
      bright,
    });
    const sets = (dx: number, line = 0): number => {
      if (d === "listen" || d === "write" || d === "done") return 0;
      if (d === "words") return this.calm ? soft(own / 0.25) : soft((own - (1 - (dx - near) / span) * RUN[this.hurry] - line * 0.07) / CLOSES[this.hurry]);
      // From the moon on they are threads again.
      if (d === "goes") return this.calm ? 1 : 1 - soft((own - (Math.max(0, dx - near) / span) * 0.17) / 0.17);
      return 1;
    };
    const strips: Column[][] = [];
    /** `n` places in even steps. */
    const line = (n: number, each: (i: number) => Column) => strips.push(Array.from({ length: n + 1 }, (_, i) => each(i)));
    // The voice itself, as far as there are no letters. Where they stand in several lines, it opens and is gone.
    const begins = this.pieces.length && !small ? near + text : 0;
    if (dim < 0.99 && !this.spent && (live || d === "write" || (d === "note" && !this.pieces.length) || (d === "words" && (small ? own < 0.3 : begins < long)))) {
      const n = Math.max(2, Math.ceil((long - begins) / 2.4));
      line(n, (i) => {
        const dx = begins + ((long - begins) * i) / n;
        // What is longer than the words closes like them, and is gone.
        const set = small ? soft(own / 0.3) : sets(dx);
        return put(dx, -dx, 0, 0, set, small ? 0 : set);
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
    // The words, line by line, and in each of them from the last to the first.
    if (dim < 0.99 && d !== "done") {
      const lengths = this.long;
      const shown = this.shown;
      const reading = this.reading;
      const fades = d === "goes" && this.calm ? soft(own / 0.2) : 0;
      let dx = 0;
      let now = -1;
      for (let i = this.pieces.length - 1; i >= 0; i--) {
        const p = this.pieces[i];
        const last = p.line !== now;
        if (last) {
          now = p.line;
          dx = near + text - lengths[now] - this.pulled;
        }
        const at = dx;
        const wide = p.w.x - (last ? p.space : 0);
        dx += wide;
        // Several lines come out of the one there was. Above the first and below the last that are seen, they fade.
        const seat = now - this.first.x;
        const y = (small ? (seat - (shown - 1) / 2) * PITCH * this.open.x : 0) - (this.under.x * UNDER) / 2;
        const head = near + text - lengths[now] - this.pulled;
        const out = small ? soft(Math.max(-seat, seat - shown + 1) * 1.4) : 0;
        if (at >= long + 40 || at + wide <= -10 || wide <= 0.05 || out > 0.99) continue;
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
            const set = sets(here, now);
            // The light reads one line after the other.
            const bright = !small || d === "goes" ? undefined : mix(1, 0.62 + 0.6 * hump(now + 1 - (here - near) / Math.max(1, text) - reading, 0.42), soft((this.t - this.read) / 0.3));
            const hides = 1 - (1 - out) * (small && d === "words" ? soft((own - now * 0.05) / 0.2) : 1);
            const said = small || head > near + 1 || d === "goes" ? lined(now, here, head) : undefined;
            const bent = small && d === "goes" ? y * soft((here - R * 0.9) / 96) * (1 - soft((own - 0.2) / 0.18)) : y;
            if (empty) return put(here, -here - this.pulled, g.u0 - step * 3, g.v, 1 - (1 - fades) * (1 - hides), set, bent, bright, said);
            return put(here, -here - this.pulled, g.u0 + step * px, g.v, 1 - (1 - Math.max(gone, fades)) * (1 - hides), p.typed ? set : set * (1 + between(turn, 0, 1)), bent, bright, said);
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
      arms: this.arms,
      star: soft((this.face.x - 0.5) * 2.4),
      sparks: [this.spark(0), this.spark(0.47)],
      lit: this.lit,
      bright: this.bright,
      dark: 0.13 * (1 - soft(this.tick.x * 3)),
      tick: between(this.tick.x, 0, 1),
      broken: this.broken.x,
      ink,
      near: a,
      far: b,
      loud: this.loud,
      aura: [between(this.aura.x, 0, 1.2), this.wave * 640, this.strong * Math.exp(-this.wave * 2.1)],
      small,
      slim: small ? mix(1, 0.44, between(this.open.x, 0, 1)) : 1,
      fade: early ? [1, mix(dusk, 12, k), mix(14 + left, 14, k)] : [fuller, 66, 14],
      deep: live ? 0.35 : mix(0.35, 0.1, k),
      reach: long,
      apart: this.apart,
      strips,
    };
  }
}
