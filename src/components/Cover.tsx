// The moon of a meeting. While it is being recorded it is red and gets lit line by line, afterwards
// it takes the colours of the people. While it plays, the small one speaks along, and the big one
// tells how far it is.

import { useMemo, useRef } from "react";
import type { Brief } from "../lib/api";
import { taking, takes, useNow } from "../lib/live";
import { barOf, red } from "../lib/people";
import { heard, player, voiceNow } from "../lib/player";
import { moonOf } from "../lib/sound";
import { light } from "../lib/theme";
import { Moon, upTo, writes, type Goal } from "./Moon";

/** Each line is a part of what was recorded so far. The last one moves with the voice. */
const rising = (rows: number): Goal => {
  const time = takes();
  const slice = Math.max(1.6, (time + 0.8) / rows);
  const now = Math.floor(time / slice);
  const lit = Array.from({ length: rows }, (_, i) => {
    if (i > now) return 0;
    const from = Math.floor(i * slice);
    const part = Array.from({ length: Math.max(1, Math.ceil(slice)) }, (_, k) => taking.each[from + k]).filter((v) => v !== undefined);
    // Nobody was listening when the window wasn't open yet.
    return part.length ? 0.14 + 0.86 * Math.min(1, (part.reduce((a, b) => a + b, 0) / part.length) * 1.25) : 0.55;
  });
  return (i) => ({ v: i === now ? 0.14 + 0.86 * (taking.level[taking.level.length - 1] ?? 0) : lit[i], colour: red() });
};

/** `part`: how much of it is written down, where that is known. */
export function Cover({ b, size = 38, opens, part }: { b: Brief; size?: number; opens?: boolean; part?: number | null }) {
  const day = light.use();
  const secs = useNow((n) => (n?.id === b.id ? Math.floor(n.secs) : -1));
  const paused = useNow((n) => n?.id === b.id && n.paused);
  const p = player.use();
  const is = secs >= 0 || b.state === "recording";
  const works = b.state === "transcribing" || b.state === "summarizing";
  const plays = p.id === b.id && p.playing;
  const big = size > 60;
  const rows = big ? 15 : size < 24 ? 7 : 9;
  // Turning from red into the colours of the people may take its time. Opening one from the list may
  // not.
  const fresh = useRef(false);
  if (is || works) fresh.current = true;
  const still = useMemo<Goal>(() => {
    const lit = moonOf(b, rows);
    return (i) => ({ v: lit[i].v, colour: barOf(lit[i].who.hue) });
  }, [b.voices, b.levels, b.people.join(), rows, day]);
  const loads = works && b.state === "transcribing" && part != null && part < 1 ? part : null;
  const goal = useMemo<Goal>(() => {
    if (is) return rising(rows);
    if (loads !== null) return upTo(loads);
    if (works) return writes();
    if (!plays) return still;
    if (big)
      return (i, n, t) => {
        const at = (heard.time / heard.secs) * n;
        const s = still(i, n, t);
        const here = Math.floor(at) === i;
        return { ...s, v: here ? s.v * (0.55 + 0.45 * voiceNow().v) + 0.04 : s.v, a: i <= at ? 1 : 0.42 };
      };
    return (i, n, t) => {
      const { v, who } = voiceNow();
      const s = still(i, n, t);
      return { v: 0.12 + 0.88 * Math.min(1, v * (0.35 + 0.85 * Math.abs(Math.sin(t * (3.1 + (i % 4)) + i * 1.9)))), colour: v > 0 ? barOf(who.hue) : s.colour };
    };
  }, [is, secs, plays, still, works, loads, big, rows, day]);
  return (
    <Moon
      tile={size > 20}
      size={size}
      rows={rows}
      goal={goal}
      of={goal}
      live={(is && !paused) || plays || (works && loads === null)}
      stiff={plays && !big ? 420 : fresh.current ? 170 : 230}
      step={plays ? 0 : is ? 0.015 : fresh.current ? 0.04 : 0.022}
      opens={opens}
      blows
    />
  );
}
