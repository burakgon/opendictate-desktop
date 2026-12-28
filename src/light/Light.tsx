// The light above a page. There is one for all of them: whoever goes to another page sees it turn into what that one is
// about. It lies below what is on the page, and goes away with it when the page is scrolled.

import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { Avatar } from "../components/Avatar";
import { Moon, full } from "../components/Moon";
import { cx } from "../components/ui";
import { Cell } from "../lib/cell";
import { barOf, castOfNames } from "../lib/people";
import { isLinux } from "../lib/platform";
import { useNav } from "../lib/nav";
import { light } from "../lib/theme";
import { calm, every } from "../lib/tick";
import { Silk, type Tone } from "./silk";
import { heard, NEXT, Talk, TURNS, type Kind, type Tells } from "./talk";
import { soft } from "../strip/voice";

export interface What {
  kind: Kind;
  /** What is said, one after the other. (talk.ts tells how something in it is put right.) */
  texts?: string[];
  /** Somebody is near. Then it goes on and on. */
  near?: boolean;
  /** What is really heard, 0 to 1. */
  hears?: (() => number) | null;
  /** The same is said once more when this changes. */
  turn?: number;
  /** It was said, and stands there. */
  said?: () => void;
  /** How much of the page belongs to what stands to the left of it, in px. */
  beside?: number;
  /** Those who meet are shown right below it: here only their voices are. */
  faceless?: boolean;
}
const what = new Cell<What | null>(null);
/** Everybody who wants to show something. The last one does. */
const asked: What[] = [];
/** What it shows as long as a page is there. */
export function useLight(next: What | null) {
  const { kind, texts, near, hears, turn, said, beside, faceless } = next ?? {};
  useLayoutEffect(() => {
    if (!next) return;
    asked.push(next);
    what.set(next);
    return () => {
      asked.splice(asked.indexOf(next), 1);
      what.set(asked[asked.length - 1] ?? null);
    };
  }, [kind, texts?.join("\n"), near, hears, turn, said, beside, faceless]);
}

/** Whoever wants to know what it tells of, at the moment it happens. */
const hearers = new Set<(what: Tells) => void>();
export function whenLight(what: Tells, f: () => void) {
  const hears = (w: Tells) => w === what && f();
  hearers.add(hears);
  return () => void hearers.delete(hears);
}

/** When a page is scrolled the moon goes up into its bar, and waits there (`Docked`). So far it is scrolled until it is there. */
const WAY = 116;
/** Where it waits: that far to the left of the page's text, and in the middle of the bar. */
const DOCK = { left: 16, y: 30, r: 9 };
let goes: ((top: number) => void) | null = null;
let gone = 0;
/** The page was scrolled that far. */
export function scrolls(top: number) {
  gone = top;
  goes?.(top);
}
/** The small one in the bar. The large one becomes it. It leads back to the top. */
export function Docked({ star, up }: { star?: boolean; up: () => void }) {
  return (
    <button type="button" className="docked" aria-label="Back to the top" tabIndex={-1} onClick={up}>
      <Moon size={18} rows={7} goal={full()} star={star} />
    </button>
  );
}

/** A part of what stands there that is put right: as it was heard, as it is typed, and how wide each of them is. */
interface Part {
  el: HTMLElement;
  n: number;
  was: HTMLElement;
  is: HTMLElement;
  wide: [number, number];
}
function write(span: HTMLElement, text: string): Part[] {
  const parts: Part[] = [];
  span.replaceChildren(
    ...text
      .split(/(\{.*?\|.*?\})/)
      .filter(Boolean)
      .map((piece) => {
        const both = piece.match(/^\{(.*?)\|(.*?)\}$/);
        if (!both) return document.createTextNode(piece);
        const el = document.createElement("span");
        el.className = both[2] ? "put-right" : "put-right too-much";
        const [was, is] = both.slice(1).map((words) => el.appendChild(Object.assign(document.createElement("i"), { textContent: words })));
        parts.push({ el, n: parts.length, was, is, wide: [0, 0] });
        return el;
      }),
  );
  for (const p of parts) p.wide = [p.was.getBoundingClientRect().width, p.is.getBoundingClientRect().width];
  return parts;
}
/** What is too much closes to a line and is gone, and what stood to the left of it comes closer. The rest is only written anew. */
function turns({ el, was, is, wide: [from, to] }: Part, k: number) {
  const over = to === 0;
  el.style.width = `${(from + (to - from) * soft((k - (over ? 0.34 : 0.2)) / 0.62)).toFixed(2)}px`;
  was.style.transform = over ? `scaleY(${(1 - 0.94 * soft(k / 0.42)).toFixed(3)})` : "";
  was.style.opacity = (1 - soft(over ? (k - 0.5) / 0.4 : k / 0.4)).toFixed(3);
  is.style.opacity = soft((k - 0.2) / 0.45).toFixed(3);
}

/** Those who meet: three around a table, two on a screen. Where they are, from the moon, and where their voices begin. */
const CAST = castOfNames(["Nora", "Priya", "Me", "Kate", "Arjun"]);
const FACES: [dx: number, dy: number][] = [
  [298, -72],
  [332, -37],
  [300, -1],
  [331, 54],
  [293, 54],
];
const VOICES: [dx: number, dy: number][] = [
  [286, -72],
  [320, -37],
  [288, -1],
  [271, 46],
  [271, 63],
];
/** As far as the last of them, from the moon. */
const FAR = 350;
/** What stands to the left of it on most pages. The styles know that, too (`.page-top > p`). */
const besideOf = (col: number) => Math.max(200, Math.min(350, col - 300)) + 10;
const toneOf = (colour: string): Tone => [1, 3, 5].map((i) => parseInt(colour.slice(i, i + 2), 16) / 255) as unknown as Tone;

export function Light() {
  const now = what.use();
  const day = light.use();
  const { sets } = useNav();
  const box = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const says = useRef<HTMLSpanElement>(null);
  const lined = useRef<HTMLSpanElement>(null);
  const kept = useRef<{ talk: Talk; silk: Silk | null; run: () => void } | null>(null);
  /** Where the moon is, and how wide the page. Without a graphics card it stands there and doesn't move. */
  const [moon, setMoon] = useState({ x: 0, y: 0, r: 0, col: 752 });
  const [plain, setPlain] = useState(false);

  useEffect(() => {
    const el = box.current!;
    const talk = new Talk();
    talk.tells = (what) => hearers.forEach((f) => f(what));
    let silk: Silk | null = null;
    try {
      silk = new Silk(canvas.current!);
    } catch {
      setPlain(true);
    }
    const wide = new Map<string, number>();
    talk.wide = (text) => {
      if (!wide.has(text)) {
        const pad = says.current!.parentElement!.cloneNode() as HTMLElement;
        pad.textContent = heard(text);
        pad.style.visibility = "hidden";
        el.append(pad);
        wide.set(text, pad.offsetWidth);
        pad.remove();
      }
      return wide.get(text)!;
    };
    let last = "";
    let parts: Part[] = [];
    talk.shows = (text, came, solid, there, put) => {
      if (last !== text) parts = [says.current!, lined.current!].flatMap((span) => write(span, text));
      last = text;
      for (const [span, edge] of [[says.current!, solid], [lined.current!, came]] as const) {
        span.style.setProperty("--came", `${edge.toFixed(1)}px`);
        span.style.opacity = there.toFixed(3);
      }
      for (const p of parts) turns(p, (put - p.n * NEXT) / TURNS);
    };
    let [w, h, scale] = [0, 0, 1];
    /** How far it is on its way up into the bar. */
    const rises = (top: number) => {
      const p = talk.place;
      const k = calm() || !silk ? 0 : soft(top / WAY);
      const [x, y] = [(w - Math.min(752, w - 56)) / 2 - DOCK.left, DOCK.y];
      // It goes to the side a little later than up, and so in a bow around what stands beside it.
      const side = k * k * (1.6 - 0.6 * k);
      talk.away = k ? { x: p.x + (x - p.x) * side, y: p.y + (y - p.y) * k, r: p.r + (DOCK.r - p.r) * (1 - (1 - k) ** 2), k } : null;
      const by = says.current!.parentElement!.parentElement!;
      by.style.transform = k ? `translate(${(talk.away!.x - p.x).toFixed(1)}px, ${(talk.away!.y - p.y).toFixed(1)}px)` : "";
      el.style.setProperty("--k", k.toFixed(3));
      // Where nothing may move much, it only goes along with the page.
      const still = calm() || !silk;
      el.style.transform = still && top ? `translateY(${-Math.min(400, top)}px)` : "";
      // It is above the page, but may not go over the bar.
      el.style.setProperty("--fades", still ? Math.max(0, 1 - top / 56).toFixed(3) : "1");
      el.parentElement!.style.setProperty("--docks", soft((still ? (top - 100) / 60 : (k - 0.86) / 0.14)).toFixed(3));
      el.classList.toggle("is-away", still ? top > 280 : k >= 1);
    };
    const room = () => {
      wide.clear();
      [w, h] = [el.clientWidth, el.clientHeight];
      // On Linux it may be the processor that draws it.
      scale = Math.min(isLinux ? 1.5 : 2.5, window.devicePixelRatio || 1);
      const col = Math.min(752, w - 56);
      const r = Math.max(36, Math.min(52, col * 0.069));
      talk.place = { x: (w + col) / 2 - r - 3, y: 152, r, long: talk.reach || 440, high: r * 1.42 };
      setMoon((m) => (m.x === talk.place.x && m.r === r && m.col === col ? m : { x: talk.place.x, y: talk.place.y, r, col }));
      silk?.fit(w, h, scale);
      rises(gone);
    };
    let off: (() => void) | null = null;
    let slow = 0;
    /** Pictures that are still drawn once nothing moves any more: WebKit on Linux shows one only when the next one comes. */
    let more = 0;
    const step = (_: number, dt: number) => {
      const goes = talk.step(dt);
      silk?.draw(talk.seen);
      // Where it can't keep up it stands still, and the rest of the window doesn't have to wait for it.
      slow = dt > 0.034 ? slow + 1 : Math.max(0, slow - 0.2);
      if (slow > 40) talk.calm = true;
      if (goes) more = 3;
      if (more-- > 0) return;
      off?.();
      off = null;
    };
    const run = () => {
      if (!silk) return;
      talk.calm ||= calm();
      more = 3;
      if (!off) off = every(step);
    };
    room();
    goes = (top) => (rises(top), run());
    kept.current = { talk, silk, run };
    const seen = new ResizeObserver(() => (room(), run()));
    seen.observe(el);
    let [px, py, pt] = [0, 0, 0];
    const page = el.parentElement!;
    const moves = (e: PointerEvent) => {
      const at = el.getBoundingClientRect();
      const [x, y, t] = [e.clientX - at.left, e.clientY - at.top, e.timeStamp];
      const speed = Math.hypot(x - px, y - py) / Math.max(4, t - pt) * 1000;
      if (y < h && t - pt < 120) (talk.touch(x, y, speed), run());
      [px, py, pt] = [x, y, t];
    };
    page.addEventListener("pointermove", moves);
    const wakes = () => (talk.wake(), run());
    window.addEventListener("focus", wakes);
    return () => {
      off?.();
      seen.disconnect();
      page.removeEventListener("pointermove", moves);
      window.removeEventListener("focus", wakes);
      goes = null;
    };
  }, []);

  // What stands beside it has to be read. In a small window those who speak come closer, and a long sentence isn't written.
  const beside = now?.beside ?? besideOf(moon.col);
  const closer = Math.max(0, FAR - (moon.col - beside - moon.r));
  useEffect(() => {
    const k = kept.current;
    if (!k) return;
    const { talk } = k;
    const free = moon.col - beside - moon.r * 2.7;
    const texts = now?.texts?.filter((t) => talk.wide(t) <= free);
    talk.day = day;
    // The voice comes as far as the text beside it.
    const before = talk.reach;
    // With nothing beside it, it comes from beyond the edge of the page.
    talk.reach = beside ? Math.max(160, Math.min(440, moon.col - moon.r - beside - 17)) : Math.min(860, moon.x + 60);
    if (!before) talk.place.long = talk.reach;
    talk.people = CAST.map((p, i) => ({ dx: VOICES[i][0] - closer, dy: VOICES[i][1], tone: toneOf(barOf(p.hue)) }));
    talk.hears = now?.hears ?? null;
    talk.be(now?.kind ?? null, texts, !!now?.near, now?.turn);
    talk.nears(!!now?.near);
    talk.said = now?.said ?? (() => {});
    k.run();
    // Where nothing is written there is nothing to wait for.
    if (!k.silk || talk.calm || !texts?.length) talk.said();
  }, [now, day, moon]);

  // Nobody looks at it while the settings are in front of it.
  useEffect(() => {
    const k = kept.current;
    if (!k) return;
    const looks = () => {
      k.talk.unseen = !!sets || document.hidden || !(document.hasFocus() || kept.current?.talk.hears);
      k.talk.wake();
      k.run();
    };
    looks();
    // Nor while another app is in front of it, unless it is that of a voice.
    const on = ["focus", "blur"] as const;
    on.forEach((name) => window.addEventListener(name, looks));
    document.addEventListener("visibilitychange", looks);
    return () => {
      on.forEach((name) => window.removeEventListener(name, looks));
      document.removeEventListener("visibilitychange", looks);
    };
  }, [sets, now]);

  const meets = now?.kind === "meets" && !now.faceless;
  return (
    <div ref={box} className={cx("shine", !now && "is-off")} data-kind={now?.kind} aria-hidden="true">
      <canvas ref={canvas} />
      <div className="by-moon" style={{ left: moon.x, top: moon.y }}>
        <span className="in-light" style={{ right: moon.r * 1.62 }}>
          <span ref={says} />
          <span ref={lined} className="in-lines" />
        </span>
        <i className={cx("their-screen", meets && "there")} style={{ left: closer - 354 }} />
        {CAST.map((p, i) => (
          <span key={p.name} className={cx("speaks-too", meets && "there")} style={{ left: closer - FACES[i][0], top: FACES[i][1], transitionDelay: meets ? `${120 + i * 45}ms` : `${i * 15}ms` }}>
            <Avatar who={p} size={24} />
          </span>
        ))}
        {plain && now?.texts && (
          <span className="in-light still" style={{ right: moon.r * 1.62 }}>
            {now.texts[0].replace(/\{.*?\|(.*?)\}/g, "$1")}
          </span>
        )}
        {plain && now && (
          <span className="stands-still" style={{ left: -moon.r, top: -moon.r }}>
            <Moon size={moon.r * 2} rows={19} goal={full()} star={now.kind === "asks"} />
          </span>
        )}
      </div>
    </div>
  );
}
