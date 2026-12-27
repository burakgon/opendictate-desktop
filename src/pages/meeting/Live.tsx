// A meeting while it is being recorded. It looks like it will afterwards, only that everything still
// grows. What is said is written down in pieces, about a minute later: until then it is known when
// somebody spoke and whether it was the user, and that is what is shown.

import { motion } from "motion/react";
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type RefObject } from "react";
import { Avatar } from "../../components/Avatar";
import { Ask, Mic, MicOff } from "../../components/icons";
import { Swap, Tells } from "../../components/parts";
import { PlayIcon } from "../../components/PlayIcon";
import { useRecording } from "../../components/Recorder";
import { cx } from "../../components/ui";
import { meetings, type Meeting } from "../../lib/api";
import { BAR, bars, GAP } from "../../lib/bars";
import { clock } from "../../lib/format";
import { BEAT, onNow, taking, takes, useNow, type Stretch } from "../../lib/live";
import { quick, rise } from "../../lib/move";
import { barOf, inkOf, SOMEONE, YOU, type Cast } from "../../lib/people";
import { failed } from "../../lib/say";
import { castIn } from "../../lib/sound";
import { every } from "../../lib/tick";
import { turnsOf } from "../../lib/turns";

const hears = () => taking.level[taking.level.length - 1] ?? 0;

/** How many letters somebody says in a second, and how wide one is. */
const PACE = 14.5;
const WIDE = 7.6;
/** Lines of text are not all as long as each other. */
const ENDS = [0.985, 0.94, 0.97, 0.915, 0.955];
const MOST = 3;

/** What was said and isn't written yet: lines that grow with the voice, where the words will be. */
function Waits({ s, last, faint }: { s: Stretch; last: boolean; faint: boolean }) {
  const box = useRef<HTMLParagraphElement>(null);
  const [n, setN] = useState(1);
  const skips = Math.max(0, n - MOST);
  useLayoutEffect(() => {
    const draw = () => {
      const el = box.current;
      if (!el) return;
      const long = ((s.to - s.from) * PACE) / Math.max(20, el.parentElement!.clientWidth / WIDE);
      // Two or three letters don't begin a new line.
      setN(Math.max(1, Math.ceil(long - 0.12)));
      const speaks = last && takes() - s.to < 0.6;
      [...el.children].forEach((c, i) => {
        const part = Math.min(1, Math.max(0, long - skips - i));
        const line = c as HTMLElement;
        line.style.setProperty("--to", `${(part * ENDS[(i + skips) % ENDS.length] * 100).toFixed(2)}%`);
        line.style.setProperty("--lit", part > 0 && part < 1 && speaks ? (0.2 + 0.8 * hears()).toFixed(2) : "0.17");
      });
    };
    draw();
    return last ? every(draw) : undefined;
  }, [s, last, skips, n]);
  return (
    <p ref={box} className={cx("waits", (skips > 0 || faint) && "fades")} aria-hidden="true">
      {Array.from({ length: n - skips }, (_, i) => (
        <i key={i + skips} style={{ "--i": i } as CSSProperties} />
      ))}
    </p>
  );
}

/** A piece that was written down. The lines that stood for it become its words. */
function Piece({ text, comes }: { text: string; comes: boolean }) {
  const [is, setIs] = useState(comes);
  return (
    <p className={cx("text selectable", is && "opens")} onAnimationEnd={() => setIs(false)}>
      {is && (
        <span className="as-line" aria-hidden="true">
          <span>{text}</span>
        </span>
      )}
      <span>{text}</span>
    </p>
  );
}

/** How many of the last voices are shown before they are written down. */
const ROWS = 3;
/** Who spoke since what is written down, and a sign that changes when that does. */
function useWaiting(written: number): Stretch[] {
  const now = () => taking.stretches.filter((s) => s.to > written + 0.4);
  const [, setSign] = useState("");
  useEffect(
    () =>
      onNow(() => {
        const all = now();
        setSign(`${all.length} ${all[all.length - 1]?.from}`);
      }),
    [written],
  );
  return now();
}

export function LiveWords({ m, scroll }: { m: Meeting; scroll: RefObject<HTMLDivElement | null> }) {
  const paused = useNow((n) => !!n?.paused);
  const call = useNow((n) => !!n?.call && !n.company);
  const cast = useMemo(() => castIn(m), [m.speakers]);
  const waiting = useWaiting(m.written);
  const shown = waiting.slice(-ROWS);
  // What was there when the page was opened doesn't have to arrive any more.
  const [there] = useState(m.lines.length);
  const cuts = useRef([there]);
  if (m.lines.length > cuts.current[cuts.current.length - 1]) cuts.current.push(m.lines.length);
  const rows = useMemo(
    () =>
      turnsOf(m.lines).map((t) => {
        const ends = [...cuts.current.filter((c) => c > t.from && c < t.to), t.to];
        return { t, parts: ends.map((to, i) => ({ from: i ? ends[i - 1] : t.from, to })) };
      }),
    [m.lines],
  );
  const who = (id: number | null): Cast => cast[m.speakers.findIndex((s) => s.id === id)] ?? SOMEONE;

  // A new piece is shown from its beginning, unless somebody reads further up.
  const box = useRef<HTMLDivElement>(null);
  const low = useRef(true);
  useEffect(() => {
    const view = scroll.current;
    if (!view) return;
    const moved = () => void (low.current = view.scrollHeight - view.clientHeight - view.scrollTop < 260);
    view.addEventListener("scroll", moved, { passive: true });
    return () => view.removeEventListener("scroll", moved);
  }, []);
  useEffect(() => {
    const view = scroll.current;
    if (!view || !low.current) return;
    const fresh = m.lines.length > there ? box.current?.querySelector(`[data-from="${cuts.current[cuts.current.length - 2]}"]`) : null;
    const end = view.scrollHeight - view.clientHeight;
    const top = fresh ? fresh.getBoundingClientRect().top - view.getBoundingClientRect().top + view.scrollTop - 96 : end;
    view.scrollTo({ top: Math.min(end, top), behavior: "smooth" });
    low.current = true;
  }, [m.lines.length, shown.length, shown[shown.length - 1]?.from]);

  const rowOf = (key: string, c: Cast, from: number, children: React.ReactNode, speaks = false) => (
    <motion.div key={key} className="go" initial={{ opacity: 0, y: 14 }} animate={{ opacity: 1, y: 0 }} transition={{ type: "spring", stiffness: 300, damping: 32 }}>
      <Avatar who={c} size={28} voice={speaks && !paused && hears} />
      <div>
        <div className="name">
          <b style={{ color: inkOf(c.hue) }}>
            <Swap text={c.name} />
          </b>
          <small>{clock(from)}</small>
        </div>
        {children}
      </div>
    </motion.div>
  );
  return (
    <div ref={box} className="words live">
      <motion.p className="remind" {...rise(1)}>
        <Ask size={15} />
        <span>Let everyone know that you’re recording. What is said appears here, about a minute later.</span>
      </motion.p>
      {rows.map(({ t, parts }) =>
        rowOf(
          `w${t.from}`,
          who(t.speaker),
          m.lines[t.from].start,
          parts.map((p) => (
            <div key={p.from} data-from={p.from}>
              <Piece
                comes={p.from >= there}
                text={m.lines
                  .slice(p.from, p.to)
                  .map((l) => l.text)
                  .join(" ")}
              />
            </div>
          )),
        ),
      )}
      {shown.map((s, i) => {
        const c = s.mine ? YOU : { ...SOMEONE, name: call ? "Someone else" : "Someone" };
        return rowOf(`s${s.from}`, c, s.from, <Waits s={s} last={i === shown.length - 1} faint={i === 0 && waiting.length > ROWS} />, i === shown.length - 1);
      })}
    </div>
  );
}

/** The bar at the foot: where it plays afterwards, it listens now. */
export function Recorder() {
  const { stop, busy } = useRecording();
  const paused = useNow((n) => !!n?.paused);
  const muted = useNow((n) => !!n?.muted);
  // Around a table nobody can only listen.
  const mutes = useNow((n) => !!n && (n.call || n.muted));
  const secs = useNow((n) => Math.floor(n?.secs ?? 0));
  const box = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(
    () =>
      every(() => {
        const w = box.current?.clientWidth ?? 0;
        if (!w || !canvas.current) return;
        const all = taking.level;
        const from = Math.max(0, all.length - Math.ceil(w / (BAR + GAP)) - 1);
        // It moves on evenly, and not from bar to bar.
        const shift = w - (all.length - 1 + Math.min(1, (performance.now() - taking.at) / BEAT) - from) * (BAR + GAP);
        bars(canvas.current, w, 34, all.slice(from), {
          shift,
          light: (i) => Math.min(1, Math.max(0, ((i * (BAR + GAP) + shift) / w) * 5)),
          colour: (i) => barOf(taking.mine[from + i] ? "you" : "someone"),
        });
      }),
    [],
  );
  return (
    <>
      <motion.button type="button" className="play hold" aria-label={paused ? "Resume" : "Pause"} whileTap={{ scale: 0.95 }} transition={quick} onClick={() => meetings.pause(!paused).catch(failed)}>
        <PlayIcon playing={!paused} />
        <span>
          <Swap text={paused ? "Resume" : "Pause"} />
        </span>
      </motion.button>
      <div ref={box} className={cx("wave", paused && "rests")}>
        <canvas ref={canvas} />
      </div>
      <span className="time now">{clock(secs)}</span>
      {mutes && (
        <Tells text={muted ? "Your microphone is off" : "Turn your microphone off"} at="above">
          <button type="button" className={cx("icon mutes", muted && "off")} aria-label={muted ? "Turn your microphone on" : "Turn your microphone off"} aria-pressed={muted} onClick={() => meetings.mute(!muted).catch(failed)}>
            {muted ? <MicOff /> : <Mic />}
          </button>
        </Tells>
      )}
      <motion.button type="button" className="ends" disabled={busy} whileTap={{ scale: 0.96 }} transition={quick} onClick={stop}>
        <i />
        Stop
      </motion.button>
    </>
  );
}
