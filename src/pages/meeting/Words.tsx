// Every word. While it plays, what is being said stands out and the rest steps back.

import { memo, useEffect, useMemo, useRef, useState, type RefObject } from "react";
import { Avatar } from "../../components/Avatar";
import { Marked, wordsOf } from "../../components/Find";
import { Swap } from "../../components/parts";
import type { Line, Meeting } from "../../lib/api";
import { useCell } from "../../lib/cell";
import { clock } from "../../lib/format";
import { inkOf, SOMEONE, type Cast } from "../../lib/people";
import { heard, onFrame, player, seek, voiceNow } from "../../lib/player";
import { castIn } from "../../lib/sound";
import { turnsOf, type Turn } from "../../lib/turns";
import { cx } from "../../components/ui";
import { Who } from "./People";

/** The line that is being said right now: its words light up one after the other. */
function Now({ l }: { l: Line }) {
  const box = useRef<HTMLSpanElement>(null);
  const words = l.text.split(" ");
  useEffect(() => {
    const all = [...(box.current?.children ?? [])];
    // The words come at the pace they are long.
    const long = words.reduce((a, w) => a + w.length + 2, 0);
    let sum = 0;
    const from = words.map((w) => {
      sum += w.length + 2;
      return (sum - w.length - 2) / long;
    });
    const paint = () => {
      const p = (heard.time - l.start) / Math.max(0.3, l.end - l.start);
      all.forEach((el, i) => el.classList.toggle("heard", p >= from[i]));
    };
    paint();
    return onFrame(paint);
  }, []);
  return (
    <span ref={box}>
      {words.map((w, i) => (
        <span key={i} className="word">
          {w}{" "}
        </span>
      ))}
    </span>
  );
}

interface GoProps {
  m: Meeting;
  t: Turn;
  who: Cast;
  /** Their place in `speakers`. */
  n: number;
  /** The same person as before. */
  same: boolean;
  /** The line that is being said, if it is one of these. */
  now: number;
  /** All of it was said already. */
  past: boolean;
  query: string;
  shown: number | null;
}
const loud = () => voiceNow().v;
const Go = memo(function Go({ m, t, who, n, same, now, past, query, shown }: GoProps) {
  const words = wordsOf(query);
  const here = now >= 0;
  const start = m.lines[t.from].start;
  const label = who.hue === "someone" && !/\d$/.test(who.name) ? "Someone" : who.name;
  return (
    <div className={cx("go", here && "here", same && "same")}>
      {same ? <span className="no-face" /> : <Avatar who={who} size={28} voice={here && loud} />}
      <div>
        <div className="name">
          <Who m={m} who={n} part={[t.from, t.to]} className="called" title={who.known ? undefined : "Who is this?"}>
            <b style={{ color: inkOf(who.hue) }}>
              <Swap text={label} />
            </b>
          </Who>
          <button type="button" className="when-of" disabled={!m.sound} aria-label={`Play from ${clock(start)}`} onClick={() => seek(start, true)}>
            {clock(start)}
          </button>
        </div>
        <p className="text selectable">
          {m.lines.slice(t.from, t.to).map((l, i) => {
            const at = t.from + i;
            const hit = words.length > 0 && words.some((w) => l.text.toLowerCase().includes(w.toLowerCase()));
            return (
              <span
                key={at}
                data-line={at}
                data-hit={hit || undefined}
                className={cx("line", at === now ? "is-now" : (past || (here && at < now)) && "past", at === shown && "shown")}
                // A click plays from here. Whoever only marks something to copy it is left alone.
                onClick={() => m.sound && !window.getSelection()?.toString() && seek(l.start, true)}
              >
                {at === now && !words.length ? <Now l={l} /> : words.length ? <Marked text={l.text} words={words} /> : l.text}{" "}
              </span>
            );
          })}
        </p>
      </div>
    </div>
  );
});

/** `show`: a line somebody was looking for. `more`: the rest is still being written down. */
export function Words({ m, scroll, query = "", show, more }: { m: Meeting; scroll: RefObject<HTMLDivElement | null>; query?: string; show?: { line: number }; more?: boolean }) {
  const playing = useCell(player, (p) => p.id === m.id && p.playing);
  const line = useCell(player, (p) => (p.id === m.id && p.playing ? p.line : -1));
  const box = useRef<HTMLDivElement>(null);
  const touched = useRef(-1e9);
  const [shown, setShown] = useState<number | null>(null);
  const all = useMemo(() => turnsOf(m.lines), [m.lines]);
  const cast = useMemo(() => castIn(m), [m.speakers]);
  const place = useMemo(() => new Map(m.speakers.map((s, i) => [s.id, i])), [m.speakers]);

  useEffect(() => {
    if (!show) return;
    box.current?.querySelector(`[data-line="${show.line}"]`)?.scrollIntoView({ block: "center" });
    setShown(show.line);
    const over = window.setTimeout(() => setShown(null), 2400);
    return () => window.clearTimeout(over);
  }, [show]);

  // It goes along with the voice, unless somebody scrolls.
  useEffect(() => {
    const el = scroll.current;
    const touch = () => void (touched.current = performance.now());
    el?.addEventListener("wheel", touch, { passive: true });
    el?.addEventListener("pointerdown", touch, { passive: true });
    return () => {
      el?.removeEventListener("wheel", touch);
      el?.removeEventListener("pointerdown", touch);
    };
  }, []);
  useEffect(() => {
    if (!playing || line < 0 || performance.now() - touched.current < 3000) return;
    const el = box.current?.querySelector(".line.is-now");
    const view = scroll.current;
    if (!el || !view) return;
    const [a, b] = [el.getBoundingClientRect(), view.getBoundingClientRect()];
    const to = a.top - b.top - b.height * 0.36;
    if (Math.abs(to) > 40) view.scrollBy({ top: to, behavior: "smooth" });
  }, [line, playing]);

  return (
    <div ref={box} className={cx("words", playing && "playing")}>
      {all.map((t, i) => {
        const n = t.speaker === null ? -1 : (place.get(t.speaker) ?? -1);
        return (
          <Go
            key={t.from}
            m={m}
            t={t}
            who={cast[n] ?? SOMEONE}
            n={n}
            same={i > 0 && all[i - 1].speaker === t.speaker}
            now={line >= t.from && line < t.to ? line : -1}
            past={line >= t.to}
            query={query}
            shown={shown !== null && shown >= t.from && shown < t.to ? shown : null}
          />
        );
      })}
      {more && (
        <div className="go">
          <span className="no-face" />
          <div className="waits reads" aria-hidden="true">
            <i style={{ "--to": "88%" } as React.CSSProperties} />
            <i style={{ "--to": "61%", "--i": 1 } as React.CSSProperties} />
          </div>
        </div>
      )}
    </div>
  );
}
