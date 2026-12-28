// A line becomes a panel, and later goes back into it. Springs pull its edges apart. The signs and names that are in both fly from
// the one to the other, and the rest comes as soon as there is room for it. It can turn round at any moment.

import { Spring } from "../strip/voice";
import { calm, every } from "./tick";

interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}
interface Piece {
  el: HTMLElement;
  /** From where it is in the panel to where it is in the line, in px, and how much smaller it is there. */
  dx: number;
  dy: number;
  by: number;
  /** It says something else there: the one goes while the other comes. */
  turns: boolean;
  /** So much of it is there at rest: what is switched off is dimmer. */
  full: number;
  /** It stands behind another in the line. It falls before it goes to the side, so it doesn't go over that one. */
  falls: boolean;
  /** Where its upper edge is in the panel. */
  top: number;
}
interface Rest {
  el: HTMLElement;
  top: number;
  high: number;
  full: number;
  /** Something flies over the place where it is. It waits for that. */
  late: boolean;
  /** What comes from above it, and lies on it until it has gone by. */
  under: Piece[];
}

const mix = (a: number, b: number, k: number) => a + (b - a) * k;
const within = (v: number, a: number, b: number) => Math.max(a, Math.min(b, v));
const soft = (v: number) => {
  const k = within(v, 0, 1);
  return k * k * (3 - 2 * k);
};
const px = (v: number) => `${v.toFixed(2)}px`;
/** So round are the corners of the panel. */
const ROUND = 22;
/** As far as it stays from the edge of the window. */
const EDGE = 12;
/** What it needs at least, before it comes up over the light. */
const LEAST = 430;

export class Unfolds {
  private side = new Spring(0, 360, 0.86);
  private down = new Spring(0, 270, 0.88);
  private tall = new Spring(0, 430, 0.96);
  private a: Box = { x: 0, y: 0, w: 0, h: 0 };
  /** How round the line is. */
  private round = ROUND;
  /** As far as the page still has to go. */
  private slides: [number, number] = [0, 0];
  private x = 0;
  private pieces: Piece[] = [];
  private rest: Rest[] = [];
  private off: (() => void) | null = null;
  private from: HTMLElement | null = null;
  private closes: (() => void) | null = null;
  private moved: (() => void) | null = null;

  /** `box`: the panel. `was`: where the line is drawn once more, to go. `holds`: what is in the panel. */
  constructor(
    private box: HTMLElement,
    private was: HTMLElement,
    private holds: HTMLElement,
    private wide: number,
  ) {}

  private get win(): Box {
    const r = (document.querySelector(".win") ?? document.body).getBoundingClientRect();
    return { x: r.left, y: r.top, w: r.width, h: r.height };
  }
  /** Where the line is, once the page it is on has come in. */
  private look() {
    const r = this.from!.getBoundingClientRect();
    this.slides = [0, 0];
    for (let el = this.from!.parentElement; el && !el.classList.contains("win"); el = el.parentElement) {
      const { transform } = getComputedStyle(el);
      if (transform === "none") continue;
      const { m41, m42 } = new DOMMatrix(transform);
      this.slides = [this.slides[0] + m41, this.slides[1] + m42];
    }
    this.a = { x: r.left - this.slides[0], y: r.top - this.slides[1], w: r.width, h: r.height };
    this.round = Math.min(r.height / 2, parseFloat(getComputedStyle(this.from!).borderTopLeftRadius) || 0);
  }
  /** Where the panel is: with one of its sides where the line has it, and all of it in the window. */
  private put() {
    const { a, win } = this;
    const right = a.x + a.w / 2 > win.x + win.w * 0.4;
    this.x = Math.round(within(right ? a.x + a.w - this.wide : a.x, win.x + EDGE, win.x + win.w - EDGE - this.wide));
    this.box.style.setProperty("--most", px(this.most));
  }
  get most() {
    const { a, win } = this;
    return Math.floor(Math.max(Math.min(LEAST, win.h - 64), win.y + win.h - EDGE - a.y));
  }
  private topOf(high: number) {
    return Math.min(this.a.y, this.win.y + this.win.h - EDGE - high);
  }

  /** It is on its way back. */
  get closing() {
    return !!this.closes;
  }
  /** `from`: the line. Without one it only comes. `tall`: how tall what is in it is, once it knows how much room there is. */
  open(from: HTMLElement | null, tall: () => number) {
    this.closes = null;
    this.from = from?.isConnected ? from : null;
    const { win } = this;
    if (this.from) this.look();
    else [this.a, this.round] = [{ x: win.x + win.w - 28 - this.wide, y: win.y + 206, w: this.wide, h: 34 }, ROUND];
    this.put();
    const high = tall();
    if (!this.off) this.tall.jump(high);
    this.tall.to = high;
    this.box.style.visibility = "visible";
    this.box.classList.remove("is-going");
    this.rests();
    if (!this.from || calm()) {
      this.side.jump(1);
      this.down.jump(1);
      this.pieces = this.rest = [];
      this.was.replaceChildren();
      this.draw();
      this.box.animate([{ opacity: 0, transform: `${this.box.style.transform} scale(${calm() ? 1 : 0.96})` }, {}], { duration: 170, easing: "ease-out" });
    } else {
      this.pair();
      this.from.style.visibility = "hidden";
      this.pull(1);
    }
  }
  /** Something else is below the pointer now. What it lies on by chance isn't lit up before it moves. */
  rests() {
    this.moved?.();
    let at: { x: number; y: number } | null = null;
    const moves = (e: PointerEvent) => {
      at ??= { x: e.clientX, y: e.clientY };
      if (Math.hypot(e.clientX - at.x, e.clientY - at.y) < 4) return;
      this.moved?.();
    };
    this.moved = () => {
      this.box.classList.remove("is-new");
      window.removeEventListener("pointermove", moves);
      this.moved = null;
    };
    this.box.classList.add("is-new");
    window.addEventListener("pointermove", moves);
  }
  /** What is in it is that tall now. */
  fits(high: number) {
    if (this.tall.to === high) return;
    this.tall.to = high;
    if (calm() || !this.box.style.visibility) {
      this.tall.jump(high);
      if (this.box.style.visibility) this.draw();
    } else this.run();
  }
  /** The window has another size, or the line has. */
  again() {
    if (this.from?.isConnected) this.look();
    this.put();
    this.draw();
  }
  close(done: () => void) {
    const { from } = this;
    this.closes = () => {
      if (from) from.style.visibility = "";
      done();
    };
    this.box.classList.add("is-going");
    const seen = from?.isConnected && from.getBoundingClientRect().width > 0;
    if (!seen || calm()) {
      this.off?.();
      this.off = null;
      const end = this.closes;
      this.box.animate([{}, { opacity: 0 }], { duration: 110, fill: "forwards" }).onfinish = end;
      return;
    }
    this.look();
    this.pair();
    this.pull(0);
  }
  end() {
    this.off?.();
    this.moved?.();
    if (this.from) this.from.style.visibility = "";
  }

  private pull(to: 0 | 1) {
    this.side.to = this.down.to = to;
    // It goes faster than it comes.
    [this.side.stiff, this.down.stiff] = to ? [360, 270] : [520, 460];
    this.run();
  }
  /** Finds what is in both, and draws the line once more, without that. */
  private pair() {
    const [from, box] = [this.from!, this.holds];
    const twin = (from.querySelector(":scope > .byline-in") ?? from).cloneNode(true) as HTMLElement;
    // What is drawn on a canvas isn't copied with it.
    const drawn = from.querySelectorAll("canvas");
    twin.querySelectorAll("canvas").forEach((c, i) => c.getContext("2d")?.drawImage(drawn[i], 0, 0));
    twin.removeAttribute("id");
    twin.style.visibility = "visible";
    if (twin.tagName === "BUTTON") twin.classList.add("bare-twin");
    this.was.style.width = px(this.a.w);
    this.was.style.height = px(this.a.h);
    this.was.replaceChildren(twin);

    // Where everything is in the panel once it is open.
    const inside = box.getBoundingClientRect();
    const top = this.topOf(this.tall.to);
    const place = (el: HTMLElement) => {
      const style = el.style.transform;
      el.style.transform = "none";
      const r = el.getBoundingClientRect();
      el.style.transform = style;
      return { x: r.left - inside.left + this.x, y: r.top - inside.top + top, w: r.width, h: r.height };
    };
    this.clear();
    const full = (el: HTMLElement) => parseFloat(getComputedStyle(el).opacity);
    const flies = new Set<HTMLElement>();
    for (const el of box.querySelectorAll<HTMLElement>("[data-piece]")) {
      const other = from.querySelector<HTMLElement>(`[data-piece="${el.dataset.piece}"]`);
      const r = other?.getBoundingClientRect();
      if (!r?.width) continue;
      const p = place(el);
      const size = (x: HTMLElement) => parseFloat(getComputedStyle(x).fontSize);
      const by = el.dataset.piece!.startsWith("sign") ? r.width / p.w : size(other!) / size(el);
      const turns = !el.dataset.piece!.startsWith("sign") && el.textContent !== other!.textContent;
      const [x, y] = [r.left - this.slides[0], r.top - this.slides[1]];
      this.pieces.push({ el, dx: x - p.x, dy: y + r.height / 2 - p.y - p.h / 2, by, turns, full: full(el), falls: !!other!.closest("[data-falls]"), top: p.y - top });
      flies.add(el);
      if (!turns) twin.querySelector<HTMLElement>(`[data-piece="${el.dataset.piece}"]`)!.style.visibility = "hidden";
    }
    // Whatever isn't in the line comes with the rest.
    for (const el of box.querySelectorAll<HTMLElement>("[data-in], [data-late], [data-piece]")) {
      if (flies.has(el)) continue;
      const p = place(el);
      const ends = p.y - top + p.h;
      const name = el.parentElement?.closest<HTMLElement>("[data-piece]");
      this.rest.push({ el, top: p.y - top, high: p.h, full: full(el), late: "late" in el.dataset && !!name && flies.has(name), under: this.pieces.filter((x) => x.dy < 0 && x.top - ends > 6) });
    }
  }
  private clear() {
    for (const { el } of this.pieces) el.style.transform = el.style.transformOrigin = el.style.opacity = "";
    for (const { el } of this.rest) el.style.opacity = "";
    this.pieces = [];
    this.rest = [];
  }

  private run() {
    this.off ??= every((_, dt) => {
      this.side.step(dt);
      this.down.step(dt);
      this.tall.step(dt);
      this.draw();
      const still = (s: Spring, by: number) => Math.abs(s.to - s.x) < by && Math.abs(s.v) < by * 12;
      // Back in its line, nobody waits for the last tenth of a pixel.
      const over = this.down.to === 0 ? this.down.x < 0.012 && this.side.x < 0.02 : still(this.side, 0.0004) && still(this.down, 0.0004) && still(this.tall, 0.06);
      if (!over) return;
      this.off?.();
      this.off = null;
      if (this.down.to === 0) return this.closes?.();
      this.side.jump(1);
      this.down.jump(1);
      this.tall.jump(this.tall.to);
      this.clear();
      this.was.replaceChildren();
      this.draw();
    });
  }
  private draw() {
    const { a, x, wide, box } = this;
    const [kx, ky] = [this.side.x, this.down.x];
    const at = this.topOf(this.tall.x);
    const [left, right] = [mix(a.x, x, kx), mix(a.x + a.w, x + wide, kx)];
    const [top, high] = [mix(a.y, at, ky), mix(a.h, this.tall.x, ky)];
    const rest = !this.off;
    box.style.transform = `translate(${rest ? Math.round(left) : left.toFixed(2)}px, ${rest ? Math.round(top) : top.toFixed(2)}px)`;
    box.style.width = px(right - left);
    box.style.height = px(high);
    box.style.borderRadius = px(mix(this.round, ROUND, within(ky, 0, 1)));
    box.style.setProperty("--k", within(ky, 0, 1).toFixed(3));
    // What is in it stands where it belongs. The edges go over it.
    this.holds.style.transform = `translate(${(x - left).toFixed(2)}px, ${(at - top).toFixed(2)}px)`;
    this.was.style.transform = `translate(${(a.x - left).toFixed(2)}px, ${(a.y - top).toFixed(2)}px)`;
    this.was.style.opacity = (1 - soft(ky / 0.34)).toFixed(3);
    /** How far above its place it still is. */
    const above = (p: Piece) => p.dy * (p.falls ? (1 - ky) ** 2 : 1 - ky);
    for (const p of this.pieces) {
      p.el.style.transformOrigin = "0 50%";
      p.el.style.transform = `translate(${(p.dx * (1 - (p.falls ? kx * kx : kx))).toFixed(2)}px, ${above(p).toFixed(2)}px) scale(${mix(p.by, 1, ky).toFixed(4)})`;
      if (p.turns) p.el.style.opacity = (p.full * soft((ky - 0.08) / 0.4)).toFixed(3);
    }
    const [fresh, last] = [soft((ky - 0.22) / 0.42), soft((ky - 0.86) / 0.12)];
    for (const r of this.rest) {
      const free = r.under.reduce((k, p) => Math.min(k, soft((p.top + above(p) - r.top - r.high + 7) / 13)), 1);
      r.el.style.opacity = (r.full * (r.late ? last : fresh * free * soft((high - r.top - r.high * 0.3) / (r.high * 0.7 + 14)))).toFixed(3);
    }
  }
}
