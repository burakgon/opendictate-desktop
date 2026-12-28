// How the large light moves. Somebody speaks, and what they said closes and is a line of text. Or somebody asks for
// something: then it is blue, and a star. Or several people speak, and all of it runs into one moon. From one to the other
// it never breaks off. silk.ts draws it.

import { soft, Spring } from "../strip/voice";
import { LINES, PLACES, VOICES, type Look, type Tone } from "./silk";

/** What it is about: words that are typed, a command, a meeting, names it has learned, or what is recorded right now. */
export type Kind = "speaks" | "asks" | "meets" | "names" | "records";
/** Somebody who is there: how far from the moon, to the left and down, and in which colour. */
export interface Person {
  dx: number;
  dy: number;
  tone: Tone;
}

const between = (x: number, a: number, b: number) => Math.max(a, Math.min(b, x));
const mix = (a: number, b: number, k: number) => a + (b - a) * k;
const ease = (dt: number, k: number) => 1 - Math.exp(-dt * k);

/** How far a voice runs in a second. */
const PACE = 205;
/** Seconds: until a line is letters, how long it stays, and until it is a voice again. */
const [CLOSES, STAYS, OPENS] = [0.62, 2.5, 0.5];
/** What is between the braces is put right once it stands there: {as it was heard|as it is typed}. */
export const heard = (text: string) => text.replace(/\{(.*?)\|.*?\}/g, "$1");
export const typed = (text: string) => text.replace(/\{.*?\|(.*?)\}/g, "$1");
/** Seconds: until that begins, how long it takes for a part, from one part to the next, and how long it stays afterwards. */
export const [WAITS, TURNS, NEXT, AFTER] = [0.5, 0.52, 0.1, 1.9];
/** From the moon to the first letter, as parts of its size, and over how many px it closes. */
const GAP = 0.62;
const SOFT = 34;
/** So long it goes on when nobody comes near. */
const RESTS = 11;
/** What is remembered of a voice, in moments, and how many of them there are in a second. */
const KEEP = 640;
const KEPT = 120;

/** Somebody who speaks: words, each of its own length and loudness, and now and then a breath. */
class Speech {
  private words: [at: number, wide: number, high: number][] = [];
  private to = 0;
  private n: number;
  constructor(seed: number) {
    this.n = seed * 7919 + 13;
  }
  private next() {
    return (this.n = (this.n * 16807) % 2147483647) / 2147483647;
  }
  at(t: number): number {
    if (t < 0) return 0;
    while (this.to < t + 1) {
      const wide = 0.075 + this.next() * 0.085;
      this.words.push([this.to + wide * 1.2, wide, 0.4 + 0.75 * this.next()]);
      this.to += wide * (2 + this.next() * 1.3) + (this.next() < 0.16 ? 0.17 : 0);
    }
    let v = 0;
    for (const [at, wide, high] of this.words) if (Math.abs(t - at) < wide * 3) v += high * Math.exp(-(((t - at) / wide) ** 2));
    return 1 - Math.exp(-v * 1.35);
  }
}

type Doing = "rests" | "speaks" | "closes" | "stands" | "opens";
/** What the text that is shown needs to know: how far it came, in px from its left end, whether it leaves, and since when it is
 *  being put right, in seconds. */
export type Shows = (text: string, came: number, solid: number, there: number, put: number) => void;
/** What the light tells of: a voice becomes words, they are put right, or what was wished for is done. */
export type Tells = "speaks" | "asks" | "writes" | "tidies" | "does";

export class Talk {
  kind: Kind | null = null;
  day = false;
  calm = false;
  /** Where the moon is, and how much room there is for the voice. */
  place = { x: 0, y: 0, r: 46, long: 500, high: 66 };
  /** As far as the voice may come on this page, or nothing where it never changes. */
  reach = 0;
  people: Person[] = [];
  shows: Shows = () => {};
  /** How wide a text is. */
  wide: (text: string) => number = () => 200;
  /** What is really heard, 0 to 1, or nothing. */
  hears: (() => number) | null = null;
  /** Another window is in front of it. It goes on only with what is really heard. */
  unseen = false;
  /** The page is scrolled, and it is on its way up into the bar: where it is meanwhile, and how far, 0 to 1. */
  away: { x: number; y: number; r: number; k: number } | null = null;
  /** The text that was asked for stands there. */
  said: () => void = () => {};
  tells: (what: Tells) => void = () => {};

  private texts: string[] = [];
  private turn = 0;
  private asked = 0;
  /** What stands there, or closes, or leaves. */
  private shown = "";
  /** Since when it is being put right, or -1. */
  private put = -1;
  /** Something new waits for what stands there to leave. */
  private waits = false;
  private again = false;
  private doing: Doing = "rests";
  private own = 0;
  private idle = 0;
  private t = 0;
  private flow = 2.6;
  private quick = 0.2;
  private along = 1;
  private bright = new Spring(0, 60, 1);
  private runs = new Spring(0.1, 22, 0.86);
  private star = new Spring(0, 95, 0.78);
  private apart = new Spring(0, 34, 0.86);
  private blue = new Spring(0, 90, 1);
  private red = new Spring(0, 90, 1);
  /** How far to the left there is anything at all: before it closes it draws together to where the letters will be. */
  private ends = new Spring(600, 150, 1);
  private loud = 0;
  /** What is heard comes in steps. It is drawn without them. */
  private ear = 0;
  private near = 0;
  private isNear = false;
  private speech = new Speech(4);
  private theirs = Array.from({ length: VOICES }, (_, i) => new Speech(11 + i * 5));
  private since = -100;
  private was = new Float32Array(KEEP);
  private rest = 0;
  private push = new Float32Array(PLACES);
  private pushes = new Float32Array(PLACES);
  private touched = 0;
  private look: Look;
  private tones = new Float32Array(VOICES * 3).fill(1);

  constructor() {
    this.look = { x: 0, y: 0, r: 46, long: 500, high: 66, flow: 0, t: 0, star: 0, loud: 0, lit: new Float32Array(LINES).fill(1), shine: new Float32Array(LINES).fill(1), ink: new Float32Array(LINES * 3).fill(1), voice: new Float32Array(PLACES * (VOICES + 1) * 4), apart: 0, lanes: new Float32Array(LINES * 4), shut: [1e6, SOFT, 6.4, 0], bright: 0, body: 1, ground: 0, day: false };
  }

  /** From now on it is about that. `texts`: what is said, one after the other. `loops`: until something else comes. */
  be(kind: Kind | null, texts: string[] = [], loops = false, turn = 0) {
    const same = kind === this.kind && texts.join() === this.texts.join() && turn === this.asked;
    this.asked = turn;
    this.wake();
    const goes = loops && !this.again;
    this.again = loops;
    // Somebody comes near again: it is told once more.
    if (same) return void (goes && this.doing === "rests" && this.begins());
    const other = kind !== this.kind;
    const fresh = !other && kind === "names";
    this.kind = kind;
    this.texts = texts;
    this.turn = 0;
    if (other && kind && this.bright.x < 0.05) this.runs.jump(0.1);
    this.bright.to = kind ? 1 : 0;
    this.runs.to = 1;
    this.star.to = kind === "asks" ? 1 : 0;
    this.blue.to = kind === "asks" ? 1 : 0;
    this.red.to = kind === "records" ? 1 : 0;
    this.apart.to = kind === "meets" ? 1 : 0;
    // What stands there leaves. Then the next one begins to speak.
    this.waits = true;
    if (this.doing === "closes" || this.doing === "stands") this.set("opens");
    else if (this.doing !== "opens") this.begins();
    // A name that was just written down is drawn at once.
    if (fresh && this.doing === "rests") this.own = 0.62;
  }
  /** Somebody comes near, or goes. */
  nears(is: boolean) {
    this.isNear = is;
    this.wake();
  }
  wake() {
    if (!this.unseen) this.idle = 0;
  }
  /** The pointer goes through the threads. */
  touch(x: number, y: number, speed: number) {
    const { place: p } = this;
    const dx = p.x - x;
    if (dx < 0 || dx > p.long || Math.abs(y - p.y) > p.high * 1.3) return;
    this.touched = 1;
    this.wake();
    const at = (dx / p.long) * PLACES;
    for (let i = Math.max(0, Math.floor(at - 40)); i < Math.min(PLACES, at + 40); i++) this.pushes[i] += Math.min(1, speed / 900) * 0.9 * Math.exp(-(((i - at) / 13) ** 2));
  }

  private set(doing: Doing) {
    if (doing === "closes") this.shown = this.text;
    // Half put right it doesn't go back.
    if (this.put >= 0) this.shown = typed(this.shown);
    this.put = -1;
    if (doing === "closes" && this.kind === "speaks") this.tells("writes");
    if (doing === "stands" && this.kind === "asks") this.tells("does");
    this.doing = doing;
    this.own = 0;
  }
  private begins() {
    this.waits = false;
    if (!this.texts.length || this.calm || this.kind === "meets") return this.set("rests");
    if (this.kind === "names") return this.set("rests");
    this.speech = new Speech(3 + this.turn * 4 + (this.kind === "asks" ? 2 : 0));
    this.since = this.t;
    this.set("speaks");
    this.tells(this.kind === "asks" ? "asks" : "speaks");
  }
  private get text() {
    return this.texts[this.turn % Math.max(1, this.texts.length)] ?? "";
  }
  private get gap() {
    return this.place.r * (1 + GAP);
  }

  /** Whether there is anything to be seen that moves. */
  step(dt: number): boolean {
    if (this.calm) return this.stands();
    this.t += dt;
    this.own += dt;
    this.idle = Math.max(this.idle + dt, this.unseen ? RESTS + 4 : 0);
    const { doing: d, own } = this;
    const heard = this.hears?.() ?? null;
    this.ear += ((heard ?? 0) - this.ear) * ease(dt, (heard ?? 0) > this.ear ? 16 : 11);
    const hears = heard === null ? null : this.ear;
    const speaks = d === "speaks";
    const level = hears ?? (speaks ? this.speech.at(this.t - this.since) * (1 - soft((own - this.says) / 0.12 + 1)) : 0);
    if (hears !== null && hears > 0.04) this.wake();
    // As often as the screen draws, but kept in even steps.
    const n = Math.floor(this.rest + dt * KEPT);
    this.rest += dt * KEPT - n;
    if (n > 0) {
      this.was.copyWithin(Math.min(n, KEEP), 0);
      this.was.fill(level, 0, Math.min(n, KEEP));
    }
    this.loud += (level - this.loud) * ease(dt, level > this.loud ? 30 : 9);
    this.near += ((this.isNear ? 1 : 0) - this.near) * ease(dt, 6);
    // After a while without anybody it comes to rest, slowly.
    const awake = 1 - soft((this.idle - RESTS) / 4);
    const pace = speaks || hears !== null ? 1.15 : d === "closes" ? 0.5 : (0.34 + 0.3 * this.near + (this.kind === "meets" ? 0.24 : 0)) * awake;
    this.quick += (pace - this.quick) * ease(dt, 5);
    this.along += ((this.kind === "meets" ? -1 : 1) - this.along) * ease(dt, 4);
    this.flow += dt * this.quick * this.along;
    if (this.reach) this.place.long += (this.reach - this.place.long) * ease(dt, 7);
    const shuts = !!this.text && this.kind !== "meets" && (d === "closes" || d === "stands" || (d === "opens" && own < OPENS * 0.5) || (speaks && own > this.says - 0.34) || (d === "rests" && this.kind === "names" && own > 0.5 && this.idle < RESTS));
    this.ends.to = shuts ? this.gap + this.wide(d === "opens" ? this.shown : this.text) + 4 : this.place.long;
    for (const s of [this.bright, this.runs, this.star, this.apart, this.blue, this.red, this.ends]) s.step(dt);

    if (speaks && own > this.says) this.set("closes");
    else if (d === "closes" && own > CLOSES + 0.1) (this.set("stands"), this.said());
    else if (d === "stands" && this.shown.includes("{")) {
      if (this.put >= 0) this.put += dt;
      else if (own > WAITS) (this.put = 0), this.tells("tidies");
      if (this.put > TURNS + NEXT * (this.shown.split("{").length - 2)) {
        this.shown = typed(this.shown);
        this.put = -1;
        this.own = STAYS - AFTER;
      }
    } else if (d === "stands" && own > STAYS) this.set("opens");
    // Somebody waits for what comes next: then it goes faster.
    else if (d === "opens" && own > (this.waits ? OPENS * 0.5 : OPENS)) {
      if (this.waits) this.turn = 0;
      else this.turn++;
      this.since = -100;
      if (this.waits || (this.again && this.idle < RESTS)) this.begins();
      else this.set("rests");
    } else if (d === "rests" && this.kind === "names" && this.texts.length && own > 0.9 && this.idle < RESTS) this.set("closes");

    let moves = 0;
    if (this.touched > 0.004) {
      this.touched *= Math.exp(-dt * 0.9);
      for (let i = 0; i < PLACES; i++) {
        // A string that is let go swings back.
        const beside = ((this.push[i - 1] ?? 0) + (this.push[i + 1] ?? 0)) / 2 - this.push[i];
        this.pushes[i] += (beside * 900 - this.push[i] * 60 - this.pushes[i] * 5.5) * Math.min(dt, 0.02);
      }
      for (let i = 0; i < PLACES; i++) {
        this.push[i] = between(this.push[i] + this.pushes[i] * Math.min(dt, 0.02) * 6, -0.5, 0.7);
        moves = Math.max(moves, Math.abs(this.push[i]));
      }
    }
    this.fill();
    const settled = [this.bright, this.runs, this.star, this.apart, this.blue, this.red].every((s) => Math.abs(s.to - s.x) < 0.002 && Math.abs(s.v) < 0.01) && (!this.reach || Math.abs(this.reach - this.place.long) < 0.5);
    return !(settled && d === "rests" && this.quick < 0.004 && moves < 0.004 && this.idle > RESTS && Math.abs(this.near - (this.isNear ? 1 : 0)) < 0.01) && !(this.bright.to === 0 && this.bright.x < 0.004);
  }

  /** How long this one speaks. */
  private get says() {
    if (this.kind === "asks") return between(0.35 + this.text.length * 0.04, 0.9, 1.6);
    return between(0.55 + this.text.length * 0.052, 1.3, 2.3);
  }

  /** Whoever wants less motion sees it stand still. */
  private stands() {
    for (const s of [this.bright, this.runs, this.star, this.apart, this.blue, this.red]) s.jump(s.to);
    this.along = 1;
    this.quick = 0;
    this.place.long = this.reach || this.place.long;
    this.ends.jump(this.place.long);
    this.flow = 3.4;
    this.shown = this.text;
    this.doing = this.kind === "names" && this.texts.length ? "stands" : "rests";
    this.own = 1;
    this.fill();
    return false;
  }

  /** How high it is at a place while nobody speaks. */
  private calmly(dx: number, of: number) {
    const u = dx / 46;
    const f = this.flow;
    return 0.52 + 0.27 * Math.sin(u * 0.92 - f * 0.52 + 0.6 + of * 2.1) + 0.17 * Math.sin(u * 1.71 - f * 0.37 + 2 + of) + 0.1 * Math.sin(u * 3.05 - f * 0.81 + of * 4);
  }
  /** What was said a while ago. */
  private ago(secs: number) {
    const at = secs * KEPT;
    const i = Math.floor(at);
    if (i < 0) return this.was[0];
    return i + 1 >= KEEP ? 0 : mix(this.was[i], this.was[i + 1], at - i);
  }
  /** Whose turn it is among several, and how loud they are. */
  private turnOf(p: number, t: number) {
    // Each speaks for a while, and the end of one is the beginning of the next.
    const LONG = 1.35;
    const at = t / LONG;
    const order = [1, 3, 0, 2, 4, 1, 2, 3, 4, 0];
    let v = 0;
    for (const k of [Math.floor(at) - 1, Math.floor(at)]) {
      if (k < 0 || order[k % order.length] % this.people.length !== p) continue;
      const own = at - k;
      v += soft(own / 0.12) * (1 - soft((own - 0.92) / 0.16));
    }
    return Math.min(1, v) * this.theirs[p].at(t);
  }

  private fill() {
    const { look: k, place } = this;
    const { r } = place;
    Object.assign(k, place);
    k.t = this.t;
    k.flow = this.flow;
    k.day = this.day;
    k.star = between(this.star.x, 0, 1.06);
    k.loud = this.loud;
    k.apart = between(this.apart.x, 0, 1);
    k.bright = between(this.bright.x, 0, 1);
    k.ground = 0.052 + 0.012 * this.loud;
    // It runs out of the moon when it comes.
    k.long = Math.max(r * 2, place.long * this.runs.x);
    const night = !this.day;
    const WHITE: Tone = night ? [1, 1, 1] : [0.15, 0.15, 0.15];
    const BLUE: Tone = night ? [0.6, 0.72, 1] : [0.16, 0.42, 0.86];
    const RED: Tone = night ? [1, 0.45, 0.42] : [0.76, 0.18, 0.16];
    const [b, e] = [between(this.blue.x, 0, 1), between(this.red.x, 0, 1)];
    const one = WHITE.map((w, i) => mix(mix(w, BLUE[i], b), RED[i], e)) as unknown as Tone;

    // The one voice: what was just said, beyond it what is always there.
    const far = this.since < 0 ? -1e4 : (this.t - this.since) * PACE;
    const hears = this.hears !== null;
    const v = k.voice;
    const each = k.long / (PLACES - 1);
    for (let i = 0; i < PLACES; i++) {
      const dx = i * each;
      const rests = this.calmly(dx, 0);
      const said = hears || dx < far + 40 ? this.ago((dx - r * 0.8) / PACE) : 0;
      let level = hears ? said : mix(said, rests, soft((dx - far + 40) / 80));
      level = between(level + this.push[i] * 0.8, 0.02, 1);
      v.set([one[0], one[1], one[2], level], i * 4);
    }
    // A little smoother than it was heard, so that no thread has a corner.
    for (let pass = 0; pass < 2; pass++) for (let i = 1, last = v[3]; i < PLACES - 1; i++) [last, v[i * 4 + 3]] = [v[i * 4 + 3], (last + 2 * v[i * 4 + 3] + v[i * 4 + 7]) / 4];

    // The voices of the others, on their way to the moon.
    const all = this.people.length;
    const talks = this.isNear || this.idle < RESTS ? 1 : 1 - soft((this.idle - RESTS) / 3);
    if (k.apart > 0.001 || this.apart.to)
      for (let p = 0; p < all; p++) {
        const { dx: end, tone } = this.people[p];
        const from = (p + 1) * PLACES * 4;
        this.tones.set(tone, p * 3);
        for (let i = 0; i < PLACES; i++) {
          const dx = i * each;
          const level = 0.24 + 0.16 * this.calmly(dx * 1.4 + p * 60, p) + (this.calm ? 0.2 : talks * 0.9 * this.turnOf(p, this.t - (end - dx) / PACE)) + this.push[i] * 0.5;
          v.set([tone[0], tone[1], tone[2], between(level, 0.02, 1)], from + i * 4);
        }
      }
    for (let i = 0; i < LINES; i++) {
      const p = all ? Math.min(all - 1, Math.floor((i / LINES) * all)) : 0;
      const [a, z] = [Math.ceil((p * LINES) / Math.max(1, all)), Math.ceil(((p + 1) * LINES) / Math.max(1, all)) - 1];
      const who = this.people[p];
      k.lanes.set([who?.dy ?? 0, z > a ? ((i - a) / (z - a)) * 1.7 - 0.85 : 0, p + 1, who?.dx ?? place.long], i * 4);
      const apart = k.apart;
      const comes = all && apart > 0.01 && !this.calm ? this.turnOf(p, this.t - (who.dx - r) / PACE) * talks : 0;
      // While it closes, light goes over the lines.
      const reads = this.doing === "closes" ? 0.55 * Math.exp(-(((this.own / CLOSES) * (LINES + 8) - 4 - i) ** 2) / 14) : 0;
      k.shine[i] = mix(1, 0.84 + 0.16 * comes, apart) + reads;
      k.lit[i] = mix(1, 0.62 + 0.3 * Math.sin(i * 2.4 + 1) ** 2 + 0.38 * comes, apart);
      for (let c = 0; c < 3; c++) k.ink[i * 3 + c] = mix(one[c], who ? who.tone[c] : one[c], soft(apart * 1.2));
    }

    // It closes from the first letter to the last, and opens the other way.
    const { doing: d, own, gap } = this;
    const wide = d === "closes" || d === "stands" || d === "opens" ? this.wide(this.shown) : 0;
    const [first, last] = [gap + wide + SOFT, gap - SOFT * 1.4];
    const way = d === "closes" ? soft(own / CLOSES) : d === "stands" ? 1 : d === "opens" ? 1 - soft(own / OPENS) : 0;
    const front = wide ? mix(first, last, way) : 1e6;
    k.shut = [front, SOFT, Math.max(5.4, r * 0.14), this.ends.x];
    // Once it is letters, nothing is left of the threads.
    k.body = d === "closes" ? 1 - soft((own / CLOSES - 0.78) / 0.24) : d === "stands" ? 0 : d === "opens" ? soft(own / (OPENS * 0.5)) : 1;
    const came = gap + wide - front;
    if (this.away) {
      // The voice runs into the moon, and the moon becomes the small one.
      const { k: far, ...at } = this.away;
      const less = 1 - soft(far / 0.55);
      Object.assign(k, at, { long: Math.max(at.r * 2, k.long * less), high: k.high * (0.2 + 0.8 * less) });
      k.body *= less;
      k.bright *= 1 - soft((far - 0.86) / 0.14);
      k.ground *= 1 - far;
    }
    this.shows(wide ? this.shown : "", came, came - SOFT * (1.6 - 2.6 * way ** 3), wide ? 1 - (d === "opens" ? soft(own / (OPENS * 0.7)) : 0) : 0, this.put);
  }
  get seen(): Look {
    return this.look;
  }
}
