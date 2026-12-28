// In a browser no strip comes over the other apps. Here it comes over the lower edge of the page, and what was said flies
// from there to the cursor, as on a Mac.

import type { Status } from "../lib/api";
import { isMac } from "../lib/platform";
import { light } from "../lib/theme";
import { calm, every } from "../lib/tick";
import { Flight, LANDS } from "../strip/flight";
import { moonOf, murmur, ROOM, SILENCE, stripIn } from "../strip/shown";
import type { Strip } from "../strip/strip";

/** What is typed when the voice leaves the strip, and where. */
export interface Lands {
  to: () => DOMRect;
  types: () => void;
  lines: () => DOMRect[];
  blue: boolean;
}

let host: HTMLElement;
let over: HTMLElement;
let strip: Strip | undefined;
let flight: Flight | null = null;
let off: (() => void) | null = null;
let [t, since] = [0, 0];
let hears = false;
let up = false;
let lands: Lands | null = null;
let then: [number, () => void][] = [];

function begin() {
  host = document.body.appendChild(document.createElement("div"));
  host.style.cssText = `position:fixed;left:50%;width:${ROOM.width}px;height:${ROOM.height}px;margin-left:${-ROOM.width / 2}px;z-index:90;pointer-events:none`;
  over = document.body.appendChild(document.createElement("div"));
  over.style.cssText = "position:fixed;inset:0;z-index:91;pointer-events:none";
  strip = stripIn(host);
  strip.still = true;
}

function step(_: number, dt: number) {
  const s = strip!;
  t += dt;
  while (then.length && then[0][0] <= t) then.shift()![1]();
  s.wide = Math.min(ROOM.width - 56, innerWidth - 40);
  s.day = light.value;
  // Somebody needs a moment before they speak.
  s.step(dt, hears && t - since > 0.35 ? murmur(t) : SILENCE);
  const l = lands;
  if (l && (s.story.voice.doing === "goes" || calm())) {
    lands = null;
    if (isMac && !calm()) {
      flight = new Flight({ from: () => moonOf(s, host, up), to: l.to(), lines: l.lines, blue: l.blue, dark: !light.value }, over);
      then.push([t + LANDS, () => flight?.lands()]);
    }
    l.types();
  }
  if (flight && !flight.step(dt)) {
    flight.end();
    flight = null;
  }
  if (!s.story.voice.there && !flight && !then.length && !lands && !hears) {
    off?.();
    off = null;
  }
}

/** `at`: where the user wants to see it, if at all. */
export function tell(s: Status, l?: Lands, at: "top" | "bottom" | null = "bottom") {
  if (!at) return void l?.types();
  if (!strip) begin();
  if (!strip!.story.voice.there) {
    strip!.place((up = at === "top"));
    // A little lower than on a real screen: there is less room below the window.
    host.style.top = up ? "-8px" : "auto";
    host.style.bottom = up ? "auto" : "-12px";
  }
  if (s.phase === "idle") return void (strip!.story.voice.doing === "note" && strip!.hide());
  if (s.phase === "recording" && !hears) since = t;
  hears = s.phase === "recording";
  if (l) lands = l;
  strip!.tell(s);
  off ??= every(step);
}
