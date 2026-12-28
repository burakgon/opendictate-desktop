// The sound of the meeting, at the foot of the page. Without the sound, which may have been deleted,
// it still shows who spoke when, and leads to the words.

import { AnimatePresence, motion } from "motion/react";
import { useEffect, useMemo, useRef, useState } from "react";
import { Avatar } from "../../components/Avatar";
import { Swap } from "../../components/parts";
import { PlayIcon } from "../../components/PlayIcon";
import type { Meeting } from "../../lib/api";
import { BAR, bars, GAP } from "../../lib/bars";
import { clock } from "../../lib/format";
import { taking } from "../../lib/live";
import { quick } from "../../lib/move";
import { barOf, inkOf, SOMEONE } from "../../lib/people";
import { heard, hint, onFrame, player, seek, speed, toggle } from "../../lib/player";
import { castIn, lengthOf, lineAt, shapeOf } from "../../lib/sound";
import { light } from "../../lib/theme";
import { ease, every } from "../../lib/tick";

const SPEEDS = [1, 1.25, 1.5, 2];
const TALL = 34;
/** How bright the sound is that was not heard yet, once some of it was, what nobody points at, and all of it while nobody
 *  wants to hear it. */
const [LATER, ASIDE, RESTS] = [0.38, 0.2, 0.56];

export function Player({ m, onShow }: { m: Meeting; /** To a line of the transcript. */ onShow: (line: number) => void }) {
  const p = player.use();
  const fast = speed.use();
  const playing = p.id === m.id && p.playing;
  const secs = lengthOf(m);
  const cast = useMemo(() => castIn(m), [m.speakers]);
  const box = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const time = useRef<HTMLSpanElement>(null);
  const head = useRef<HTMLElement>(null);
  // After a recording it starts from what was just heard.
  const now = useRef<Float32Array>(Float32Array.from(taking.level.slice(-150)));
  const over = useRef<number | null>(null);
  const wake = useRef(() => {});
  const [at, setAt] = useState<number | null>(null);

  // From one meeting to the next every bar grows or shrinks to its new height, from left to right.
  useEffect(() => {
    let goal: Float32Array = new Float32Array(0);
    let who = new Int8Array(0);
    let tones: string[] = [];
    let lit = new Float32Array(0);
    let began = performance.now();
    let off: (() => void) | null = null;
    const bright = (i: number, n: number) => {
      const h = hint.value;
      const s = (i / n) * secs;
      if (h) return ("who" in h ? who[i] === h.who : s >= h.from - secs / n && s <= h.to) ? 1 : ASIDE;
      const t = (heard.time / heard.secs) * n;
      const o = over.current;
      if (i < t) return Math.min(1, LATER + (1 - LATER) * (t - i));
      if (o !== null) return i <= o * n ? 0.75 : LATER;
      return t > 0.01 || player.value.playing ? LATER : o === null ? RESTS : 0.94;
    };
    const paint = () => {
      const w = box.current?.clientWidth ?? 0;
      if (!w || !canvas.current) return;
      bars(canvas.current, w, TALL, now.current, { light: (i) => lit[i], colour: (i) => tones[i] ?? "#fff" });
      if (head.current) head.current.style.transform = `translateX(${(heard.time / heard.secs) * w}px)`;
      if (time.current) time.current.textContent = clock(heard.time);
      box.current?.setAttribute("aria-valuenow", String(Math.round(heard.time)));
      box.current?.setAttribute("aria-valuetext", clock(heard.time));
    };
    // Heights and light both go to where they belong, and then it rests.
    const step = (t: number, dt: number) => {
      let far = 0;
      const row = now.current;
      const n = goal.length;
      for (let i = 0; i < n; i++) {
        const d = goal[i] - row[i];
        far = Math.max(far, Math.abs(d));
        if (t - began > (i / n) * 260) row[i] += d * ease(dt, 13);
        const l = bright(i, n) - lit[i];
        far = Math.max(far, Math.abs(l) * 0.3);
        lit[i] += l * ease(dt, 15);
      }
      paint();
      if (far > 0.003 || player.value.playing) return;
      off?.();
      off = null;
    };
    const go = () => void (off ??= every(step));
    wake.current = go;
    const dye = () => {
      tones = Array.from(who, (w) => barOf((cast[w] ?? SOMEONE).hue));
      go();
    };
    const fit = () => {
      const w = box.current?.clientWidth ?? 0;
      const n = Math.floor((w + GAP) / (BAR + GAP));
      if (n < 2 || n === goal.length) return;
      const s = shapeOf(m, n);
      [goal, who] = [s.level, s.who as Int8Array<ArrayBuffer>];
      const [old, was] = [now.current, lit];
      now.current = Float32Array.from(goal, (_, i) => old[Math.floor((i / n) * old.length)] ?? 0);
      lit = Float32Array.from(goal, (_, i) => was[Math.floor((i / n) * was.length)] ?? 0.94);
      began = performance.now();
      dye();
    };
    fit();
    const seen = new ResizeObserver(fit);
    if (box.current) seen.observe(box.current);
    const ends = [onFrame(go), hint.subscribe(go), player.subscribe(go), light.subscribe(dye)];
    return () => {
      off?.();
      ends.forEach((f) => f());
      seen.disconnect();
    };
  }, [m.id, m.lines, m.speakers, m.levels, secs, cast]);

  const place = (e: React.PointerEvent) => {
    const r = box.current!.getBoundingClientRect();
    return Math.max(0, Math.min(1, (e.clientX - r.left) / r.width));
  };
  const line = at === null ? null : (m.lines[lineAt(m, at * secs)] ?? null);
  const near = line && line.end > at! * secs - secs * 0.02 ? line : null;
  const who = near && (cast[m.speakers.findIndex((s) => s.id === near.speaker)] ?? SOMEONE);
  return (
    <>
      {m.sound && (
        <motion.button type="button" className="play" aria-label={playing ? "Pause" : "Play"} whileTap={{ scale: 0.9 }} transition={quick} onClick={toggle}>
          <PlayIcon playing={playing} />
        </motion.button>
      )}
      <div
        ref={box}
        className="wave"
        role="slider"
        tabIndex={0}
        aria-label="Position in the recording"
        aria-valuemin={0}
        aria-valuemax={Math.round(secs)}
        aria-valuenow={Math.round(heard.time)}
        onPointerMove={(e) => {
          const x = place(e);
          over.current = x;
          setAt(x);
          if (e.buttons && m.sound) seek(x * secs);
          else wake.current();
        }}
        onPointerLeave={() => {
          over.current = null;
          setAt(null);
          wake.current();
        }}
        onPointerDown={(e) => {
          if (e.button) return;
          e.currentTarget.setPointerCapture(e.pointerId);
          if (m.sound) seek(place(e) * secs);
        }}
        onClick={(e) => {
          const r = e.currentTarget.getBoundingClientRect();
          if (!m.sound) onShow(Math.max(0, lineAt(m, ((e.clientX - r.left) / r.width) * secs)));
        }}
        onKeyDown={(e) => {
          const by = { ArrowLeft: -5, ArrowRight: 5 }[e.key];
          if (!by || !m.sound) return;
          e.preventDefault();
          seek(heard.time + by);
        }}
      >
        <canvas ref={canvas} />
        {m.sound && <i ref={head} className="head" />}
        <AnimatePresence>
          {at !== null && (
            <motion.div className="tip" style={{ left: `clamp(64px, ${at * 100}%, 100% - 8px)` }} initial={{ opacity: 0, y: 6, scale: 0.96 }} animate={{ opacity: 1, y: 0, scale: 1 }} exit={{ opacity: 0, y: 4, scale: 0.98, transition: { duration: 0.1 } }} transition={quick}>
              {who && <Avatar who={who} size={20} />}
              <span>
                {who && <b style={{ color: inkOf(who.hue) }}>{who.name}</b>} <small>{clock(at * secs)}</small>
                {near && <em>{near.text}</em>}
              </span>
            </motion.div>
          )}
        </AnimatePresence>
      </div>
      <span className="time">
        {m.sound && (
          <>
            <span ref={time}>0:00</span>
            <i>/</i>
          </>
        )}
        {clock(secs)}
      </span>
      {m.sound && (
        <button type="button" className="speed" aria-label={`Speed: ${fast} times`} onClick={() => speed.set((s) => SPEEDS[(SPEEDS.indexOf(s) + 1) % SPEEDS.length])}>
          <Swap text={`${fast}×`} />
        </button>
      )}
    </>
  );
}
