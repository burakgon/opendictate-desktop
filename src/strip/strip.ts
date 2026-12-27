// The strip at the edge of the screen on Windows and Linux: what is seen of OpenDictate in every other app. One light does
// everything in it. `story` plays what happens in the right order, `voice` moves the light, `light` draws it, and what is
// there to read lies over it. (On macOS it is native: src-tauri/src/macos/overlay.)
//
// It is there all the time and is seen by everybody who dictates, so it does without React.

import type { Status } from "../lib/api";
import { calm, every } from "../lib/tick";
import { Light } from "./light";
import { Story, type Note } from "./story";
import { H, NOTE, R, type Heard, type Sheet } from "./voice";

/** How wide the strip can be, how high if there is a lot to read, and the room around it for its shadow.
 *  The window is that large: src-tauri/src/overlay.rs. */
export const MAX = 560;
export const TALL = 112;
export const AROUND = 28;
/** Between what stands side by side, and after the last of it. */
const GAP = 14;
const AFTER = 24;
/** Where what there is to read begins. */
const TEXT = 55;
/** The time takes that much from the voice. */
const TIME = 34;
/** Seconds without a word until it is told how to end it, and until whoever has not said a word yet is told. */
const PAUSE = 0.8;
const SHY = 4;
/** What is heard comes in steps, that many a second: src-tauri/src/ear.rs */
const STEPS = 125;

const length = (secs: number) => `${Math.floor(secs / 60)}:${String(Math.floor(secs) % 60).padStart(2, "0")}`;
const SILENCE: Heard = { level: 0, hiss: 0 };
/** Where nothing can be drawn, no letters are needed. */
const NOTHING: Sheet = { wide: (word) => word.length * 9, word: (word) => ({ u0: 0, u1: 0, v: 0, w: word.length * 9 }) };

/** Reads what is heard evenly, although it comes in lumps: some of it thirty times a second, and the screen wants some
 *  at every picture. */
export class Reader {
  /** It stays that far behind, so that there is always something to read. */
  private static BEHIND = 0.06 * STEPS;
  private heard: Heard[] = [];
  /** How many there were before the first of them. */
  private gone = 0;
  private at = 0;

  /** Somebody else speaks. */
  clear() {
    this.gone += this.heard.length;
    this.heard = [];
    this.at = this.gone - Reader.BEHIND;
  }
  /** Loud and hiss, one after the other. */
  push(all: number[]) {
    for (let i = 0; i + 1 < all.length; i += 2) this.heard.push({ level: all[i], hiss: all[i + 1] });
    if (this.heard.length > 1000) this.gone += this.heard.splice(0, 500).length;
  }
  next(dt: number): Heard {
    const goal = this.gone + this.heard.length - Reader.BEHIND;
    this.at += dt * STEPS;
    const off = goal - this.at;
    this.at += Math.abs(off) > 16 ? off : off * (1 - Math.exp(-dt * 5));
    const i = Math.max(0, Math.floor(this.at));
    const k = Math.max(0, this.at) - i;
    const [a, b] = [this.heard[i - this.gone] ?? SILENCE, this.heard[i + 1 - this.gone] ?? SILENCE];
    return { level: a.level + (b.level - a.level) * k, hiss: a.hiss + (b.hiss - a.hiss) * k };
  }
}

const make = (name: string, on: Element, tag = "div") => {
  const el = document.createElement(tag);
  el.className = name;
  on.append(el);
  return el;
};

/** What there is to read beside the moon. */
class Told {
  readonly all: HTMLElement;
  /** How wide the strip is for it, from where it begins, and how high. */
  readonly size: [number, number];
  private secs: HTMLElement | null = null;
  private own = 0;

  constructor(strip: HTMLElement, note: Note, max: number) {
    // Built and measured where nothing makes it smaller or larger.
    this.all = make("told", strip);
    const words = make(`words${note.mood === "fails" ? " wordy" : ""}`, this.all);
    make("title", words).textContent = note.title;
    if (note.detail) make("detail", words).textContent = note.detail;
    if (note.mood === "red") {
      this.secs = make("secs", this.all, "span");
      this.secs.textContent = "0:00";
    }
    const time = this.secs ? GAP + Math.max(24, this.secs.offsetWidth) : 0;
    words.style.maxWidth = `${max - TEXT - time - AFTER}px`;
    // As wide as its longest line, wherever it had to be broken.
    const range = document.createRange();
    range.selectNodeContents(words);
    const lines = [...range.getClientRects()];
    const [left, right] = [Math.min(...lines.map((r) => r.left)), Math.max(...lines.map((r) => r.right))];
    const wide = Math.min(Math.ceil(right - left), words.offsetWidth);
    words.style.width = `${wide + 1}px`;
    const even = (x: number) => Math.ceil(x / 2) * 2;
    this.size = [even(TEXT + wide + 1 + time + AFTER) - NOTE, even(words.offsetHeight + 26)];
    this.all.remove();
  }

  step(dt: number, shown: boolean) {
    this.own += dt;
    this.all.classList.toggle("on", shown);
    if (this.secs) this.secs.textContent = length(this.own);
  }
}

export class Strip {
  readonly story: Story;
  readonly reader = new Reader();
  /** The system is in its light clothes. */
  day = false;
  /** Somebody else says when time goes on. */
  still = false;
  private light: Light | null = null;
  private pop: HTMLElement;
  private canvas: HTMLCanvasElement;
  /** What there is to read, up to where the glass ends. */
  private sheet: HTMLElement;
  private time: HTMLElement;
  private hint: HTMLElement;
  private ask: HTMLElement;
  /** What it is told to do with. It says "Command" while it listens. */
  private task: HTMLElement;
  private under: HTMLElement;
  private dot: HTMLElement;
  /** Seconds it has been silent long enough for the hint. */
  private hints = 0;
  private told: Told | null = null;
  /** What there was to read before. It fades. */
  private old: Told[] = [];
  private off: (() => void) | null = null;
  /** Seconds from one picture to the next, on average, and how many pixels a px may have. */
  private pace = 1 / 60;
  private cuts: ((at: number[]) => void) | null = null;
  private cut = "";
  private past: number[][] = [];
  private sharp = 3;

  constructor(
    private on: HTMLElement,
    private top = false,
  ) {
    this.pop = make("pop", on);
    this.canvas = make("light", this.pop, "canvas") as HTMLCanvasElement;
    this.sheet = make("sheet", this.pop);
    this.dot = make("dot", this.sheet);
    this.time = make("secs", this.sheet, "span");
    this.hint = make("hint", this.sheet, "span");
    this.ask = make("hint", this.sheet, "span");
    this.ask.textContent = "Say what you want";
    this.task = make("task", this.sheet, "span");
    this.task.textContent = "Command";
    this.under = make("under", this.sheet, "span");
    this.story = new Story(MAX);
    this.story.voice.left.jump(TIME);
    // The graphics card can go away, when its driver is updated or the computer wakes up, and come back.
    this.canvas.addEventListener("webglcontextlost", (e) => {
      e.preventDefault();
      this.lights(false);
    });
    this.canvas.addEventListener("webglcontextrestored", () => this.lights(true));
    this.lights(true);
    this.draw(0);
  }

  /** Without the light: some glass, a dot for the moon, and what happens in words. */
  private lights(on: boolean) {
    this.light = null;
    try {
      if (on) this.light = new Light(this.canvas);
    } catch (e) {
      console.warn(`the strip can't be drawn: ${e}`);
    }
    this.story.plain = !this.light;
    this.pop.classList.toggle("plain", !this.light);
  }

  /** Where nothing in its window can be seen through, somebody cuts the window out around it. */
  cutOut(by: ((at: number[]) => void) | null) {
    this.cuts = by;
    this.cut = "";
    this.draw(0);
  }
  /** At the upper edge of the screen? It comes from there. */
  place(top: boolean) {
    this.top = top;
  }
  tell(s: Status) {
    if (s.phase === "idle") return;
    this.story.voice.calm = calm();
    if (s.phase === "recording" && this.story.voice.doing !== "listen") this.reader.clear();
    this.story.tell(s);
    if (this.story.voice.doing === "listen" && this.story.voice.t === 0) this.hints = 0;
    this.on.setAttribute("aria-label", this.story.note ? `${this.story.note.title} ${this.story.note.detail}` : (s.message ?? ""));
    this.wake();
  }
  hide() {
    this.story.hide();
  }

  private wake() {
    if (this.still) return;
    this.off ??= every((_, dt) => this.step(dt, this.reader.next(dt)));
  }
  /** Nothing is seen any more. */
  private rest() {
    this.off?.();
    this.off = null;
    for (const t of [this.told, ...this.old]) t?.all.remove();
    this.told = null;
    this.old = [];
    this.light?.tidy();
    // Where there is no graphics card worth the name, it is drawn with fewer pixels the next time.
    if (this.pace > 0.04) this.sharp = Math.max(1, Math.min(this.sharp, window.devicePixelRatio) / 1.5);
    this.pace = 1 / 60;
  }

  step(dt: number, heard: Heard) {
    const { story } = this;
    const v = story.voice;
    v.max = Math.min(MAX, window.innerWidth - AROUND * 2);
    this.pace += (dt - this.pace) * 0.05;
    if (!v.spells) this.light?.fit(MAX + AROUND * 2, TALL + AROUND * 2, Math.min(this.sharp, window.devicePixelRatio || 1));
    const listens = v.doing === "listen" && !v.leaves;
    // Whoever holds the key for a command is asked for it, until the first word.
    const asks = listens && v.star && !v.heard && (story.hint === null || v.t < SHY);
    const hints = listens && !asks && story.hint !== null && v.silent > PAUSE && v.t > 1.4;
    this.hints = asks || hints ? this.hints + dt : 0;
    const beside = listens && !asks && !hints && v.w.x > (v.star ? 190 : 168);
    if (beside && !v.star) this.time.textContent = length(v.t);
    if (story.hint !== null && this.hint.textContent !== story.hint) this.hint.textContent = story.hint;
    // The voice leaves first.
    this.hint.classList.toggle("on", hints && this.hints > 0.2);
    this.ask.classList.toggle("on", asks && this.hints > 0.1);
    this.time.classList.toggle("on", beside && !v.star);
    this.task.classList.toggle("on", beside && v.star);
    // What was said a while ago makes room for it.
    const wide = asks ? this.ask.offsetWidth : hints ? this.hint.offsetWidth : 0;
    v.need = wide ? Math.ceil((wide + 36 + H) / 2) * 2 : 0;
    v.left.to = wide ? wide + 4 : v.star ? this.task.offsetWidth + 16 : TIME;
    if (story.under !== null && this.under.textContent !== story.under) this.under.textContent = story.under;
    if (v.under.to > 0) v.room = this.under.offsetWidth;
    this.under.classList.toggle("on", v.under.to > 0 && v.own > 0.12);
    if (story.step(dt, heard, this.light ?? NOTHING) === "measure" && story.note) {
      const told = new Told(this.on, story.note, v.max);
      this.sheet.append(told.all);
      if (this.told) this.old.push(this.told);
      this.told = told;
      story.measured(...told.size);
    }
    this.draw(dt);
    if (!v.there && !story.note) this.rest();
  }

  private draw(dt: number) {
    const v = this.story.voice;
    const scene = v.scene();
    const { w, h } = scene;
    const b = v.born.x;
    const { pop, sheet } = this;
    const [wide, tall] = [MAX + AROUND * 2, TALL + AROUND * 2];
    const up = this.top;
    pop.style.opacity = `${Math.max(0, Math.min(1, b * 1.7))}`;
    pop.style.visibility = v.there ? "visible" : "hidden";
    pop.style.transformOrigin = `50% ${up ? AROUND : tall - AROUND}px`;
    pop.style.transform = v.calm || this.cuts ? "none" : `translateY(${((up ? -30 : 30) * (1 - b)).toFixed(2)}px) scale(${(0.55 + 0.45 * b).toFixed(4)})`;
    const y = up ? AROUND : tall - AROUND - h;
    const x = wide / 2 - w / 2 + v.x.x;
    if (this.cuts) {
      // The window is cut at once, but what is drawn here is seen up to two pictures later: only what it covers in all of
      // them is left of the window.
      this.past = [...this.past.slice(-2), v.there ? [x + (this.on.clientWidth - wide) / 2, y, w, h] : [0, 0, 0, 0]];
      const from = [0, 1].map((i) => Math.max(...this.past.map((p) => p[i])));
      const size = [0, 1].map((i) => Math.max(0, Math.min(...this.past.map((p) => p[i] + p[i + 2])) - from[i]));
      const at = [...from, ...size].map(Math.round);
      if (`${at}` !== this.cut) this.cuts(at);
      this.cut = `${at}`;
    }
    sheet.style.left = `${x.toFixed(2)}px`;
    sheet.style.top = `${y.toFixed(2)}px`;
    sheet.style.width = `${w.toFixed(2)}px`;
    sheet.style.height = `${h.toFixed(2)}px`;
    sheet.style.borderRadius = `${Math.min(h / 2, 28)}px`;
    this.under.style.left = `${v.begins.toFixed(2)}px`;
    this.under.style.top = `${(h / 2 + v.below * v.under.x - 8 + (1 - v.under.x) * 4).toFixed(2)}px`;
    if (this.light) this.light.draw(scene, [v.x.x, y + h / 2 - tall / 2], this.day);
    else {
      this.dot.style.left = `${w / 2 + scene.moon[0] - 5}px`;
      this.dot.style.background = `rgb(${scene.ink.map((c) => Math.round(c * 255)).join(" ")})`;
    }
    // As soon as the moon is out of the way.
    this.told?.step(dt, v.doing === "note" && v.own > 0.09 && v.moon + w / 2 + R < NOTE + 6);
    this.old = this.old.filter((t) => {
      t.step(dt, false);
      const there = Number(getComputedStyle(t.all).opacity) > 0.01;
      if (!there) t.all.remove();
      return there;
    });
  }
}
