// The drop of glass under what is chosen. It is pulled to its place as by a spring. On its way it rises above the bar it lies
// in, and it gets longer the faster it goes. It can also be taken and moved by hand.

import { calm, every } from "./tick";

interface Seat {
  x: number;
  w: number;
}
/** How far it stands out while it is up, on every side. */
const RISES = 4;
/** What lies under it then is that much larger. */
const LENS = 0.09;

const within = (v: number, from: number, to: number) => Math.min(to, Math.max(from, v));
/** Past the ends it goes, but with less and less. */
const gives = (d: number) => (d * 14) / (d + 40);

export class Drop {
  private seats: Seat[] = [];
  private at = -1;
  private x = { is: 0, v: 0 };
  private w = { is: 0, v: 0 };
  private up = { is: 0, v: 0 };
  /** Where the hand is, and where in the drop it took hold. */
  private hand: { x: number; from: number; began: number; moved: boolean } | null = null;
  private off: (() => void) | null = null;
  private seen: ResizeObserver;

  constructor(
    private box: HTMLElement,
    private track: HTMLElement,
  ) {
    this.seen = new ResizeObserver(() => this.measure());
    this.seen.observe(track);
  }
  end() {
    this.seen.disconnect();
    this.off?.();
    this.off = null;
  }
  /** Another place in the bar, or the bar has another size: it is there at once. */
  measure() {
    this.seats = [...this.track.children].map((c) => ({ x: (c as HTMLElement).offsetLeft, w: (c as HTMLElement).offsetWidth }));
    if (this.off || !this.seats[this.at]) return;
    this.jump();
  }
  private jump() {
    const s = this.seats[this.at];
    [this.x, this.w, this.up] = [{ is: s.x, v: 0 }, { is: s.w, v: 0 }, { is: 0, v: 0 }];
    this.draw();
  }
  to(i: number) {
    if (i === this.at && !this.off) return;
    const first = this.at < 0;
    this.at = i;
    if (!this.seats.length) this.measure();
    if (!this.seats[i]) return this.box.style.setProperty("--w", "0");
    if (first || calm()) return this.jump();
    this.go();
  }
  private go() {
    this.off ??= every((_, dt) => {
      // In small steps, so that it is the same on every screen.
      for (let left = dt; left > 0; left -= 1 / 240) this.step(Math.min(left, 1 / 240));
      this.draw();
      const s = this.seats[this.at];
      if (!this.hand && s && Math.abs(s.x - this.x.is) < 0.05 && Math.abs(this.x.v) < 1 && Math.abs(s.w - this.w.is) < 0.05 && Math.abs(this.up.is) < 0.004 && Math.abs(this.up.v) < 0.05) {
        this.off?.();
        this.off = null;
        this.jump();
      }
    });
  }
  private step(dt: number) {
    const s = this.seats[this.at];
    if (!s) return;
    const pull = (m: { is: number; v: number }, to: number, k: number, c: number) => {
      m.v += ((to - m.is) * k - m.v * c) * dt;
      m.is += m.v * dt;
    };
    const { hand } = this;
    if (hand?.moved) {
      const last = this.seats[this.seats.length - 1];
      const [least, most] = [this.seats[0].x, last.x + last.w - this.w.is];
      const to = hand.x - hand.from;
      pull(this.x, to < least ? least - gives(least - to) : to > most ? most + gives(to - most) : to, 1500, 66);
      pull(this.w, this.seats[this.under()].w, 420, 38);
    } else {
      pull(this.x, s.x, 540, 36);
      pull(this.w, s.w, 540, 42);
    }
    const goes = !!hand || Math.abs(s.x - this.x.is) > 7;
    pull(this.up, goes ? 1 : 0, goes ? 760 : 430, goes ? 46 : 27);
  }
  private draw() {
    const [high, wide] = [this.track.offsetHeight, this.track.offsetWidth];
    const up = Math.max(-0.2, this.up.is);
    const longer = within(Math.abs(this.x.v) * 0.013, 0, 20) * within(up, 0, 1);
    const [w, h] = [this.w.is + 2 * RISES * up + longer, high + 2 * RISES * up - longer * 0.2];
    const from = this.x.is - (w - this.w.is) / 2;
    const over = (high - h) / 2;
    const set = (name: string, v: number | string) => this.box.style.setProperty(name, typeof v === "number" ? v.toFixed(3) : v);
    set("--x", this.x.is);
    set("--w", this.w.is);
    set("--sx", w / Math.max(1, this.w.is));
    set("--sy", h / high);
    set("--from", from);
    set("--to", from + w);
    set("--up", within(up, 0, 1));
    set("--larger", 1 + LENS * within(up, 0, 1.2));
    set("--shows", `inset(${over.toFixed(2)}px ${(wide - from - w).toFixed(2)}px ${over.toFixed(2)}px ${from.toFixed(2)}px round calc(var(--rd) * ${(w / Math.max(1, this.w.is)).toFixed(3)}) / calc(var(--rd) * ${(h / high).toFixed(3)}))`);
  }
  private under(): number {
    const mid = this.x.is + this.w.is / 2;
    const best = this.seats.reduce((a, s, i) => (Math.abs(s.x + s.w / 2 - mid) < Math.abs(this.seats[a].x + this.seats[a].w / 2 - mid) ? i : a), 0);
    return best;
  }

  /** Somebody puts a finger on it, or on another one: then it comes there. */
  takes(x: number) {
    const i = this.seats.findIndex((s) => x >= s.x && x <= s.x + s.w);
    if (i < 0) return;
    const on = x >= this.x.is && x <= this.x.is + this.w.is;
    this.at = i;
    this.hand = { x, from: on ? x - this.x.is : this.seats[i].w / 2, began: x, moved: false };
    if (calm()) this.jump();
    else this.go();
  }
  moves(x: number) {
    if (!this.hand) return;
    this.hand.x = x;
    if (Math.abs(x - this.hand.began) > 3) this.hand.moved = true;
  }
  /** It is let go. Which one it is on then. */
  lets(): number {
    if (this.hand?.moved && !calm()) this.at = this.under();
    this.hand = null;
    return this.at;
  }
  get held() {
    return !!this.hand;
  }
}
