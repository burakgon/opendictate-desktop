// Every word. While it plays, what is being said stands out and the rest steps back.

import { Fragment, memo, useEffect, useMemo, useRef, useState, type RefObject } from "react";
import { Avatar } from "../../components/Avatar";
import { Marked, wordsOf } from "../../components/Find";
import { Pen } from "../../components/icons";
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
import { AnimatePresence, motion } from "motion/react";
import { Button, Editable } from "../../components/ui";
import { Close } from "../../components/icons";
import { api, meetings } from "../../lib/api";
import { fixIn, isName, knows, learn, unlearn } from "../../lib/learn";
import { failed, say } from "../../lib/say";
import { useStore } from "../../lib/store";
import type { Tongue } from "./Tongue";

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
  /** It can be put right. */
  edits: boolean;
  onEdit: (on: boolean) => void;
  onLine: (n: number, text: string) => void;
  /** In another language, and which of the two is read. */
  tongue: Tongue | null;
  /** The how manyth of those that are seen: one comes after the other. */
  nth: number;
}
const loud = () => voiceNow().v;
const Go = memo(function Go({ m, t, who, n, same, now, past, query, shown, edits, onEdit, onLine, tongue, nth }: GoProps) {
  const words = wordsOf(query);
  const here = now >= 0;
  const start = m.lines[t.from].start;
  const other = !edits && tongue && tongue.shows !== "own" ? tongue : null;
  const label = who.hue === "someone" && !/\d$/.test(who.name) ? "Someone" : who.name;
  return (
    <div className={cx("go", here && "here", same && "same", edits && "to-edit", other && !other.lines && "translates")} style={{ "--nth": nth } as React.CSSProperties}>
      {same ? <span className="no-face" /> : <Avatar who={who} size={28} voice={here && loud} />}
      <div>
        <div className="name">
          <Who m={m} who={n} part={[t.from, t.to]} className="called" title={who.known ? "Change the name" : "Who is this?"}>
            <b style={{ color: inkOf(who.hue) }}>
              <Swap text={label} />
            </b>
            <Pen size={12} />
          </Who>
          <button type="button" className="when-of" disabled={!m.sound} aria-label={`Play from ${clock(start)}`} onClick={() => seek(start, true)}>
            {clock(start)}
          </button>
        </div>
        <p className="text selectable" key={other?.lines ? `${other.name}` : "own"} data-tongue={other?.lines ? true : undefined}>
          {m.lines.slice(t.from, t.to).map((l, i) => {
            const at = t.from + i;
            if (edits) return <Editable key={at} className={cx("line", at === shown && "shown")} label={`What ${label} said`} value={l.text} onChange={(text) => onLine(at, text)} />;
            const says = other?.lines?.[at] ?? l.text;
            const hit = words.length > 0 && words.some((w) => says.toLowerCase().includes(w.toLowerCase()));
            return (
              <span
                key={at}
                data-line={at}
                data-hit={hit || undefined}
                className={cx("line", at === now ? "is-now" : (past || (here && at < now)) && "past", at === shown && "shown")}
                // A click plays from here. Whoever only marks something to copy it is left alone.
                onDoubleClick={() => !other && !m.work && onEdit(true)}
                onClick={() => m.sound && !window.getSelection()?.toString() && seek(l.start, true)}
              >
                {at === now && !words.length ? <Now l={says === l.text ? l : { ...l, text: says }} /> : words.length ? <Marked text={says} words={words} /> : says}{" "}
              </span>
            );
          })}
        </p>
        <AnimatePresence initial={false}>
          {other?.lines && other.shows === "both" && (
            <motion.p className="really-said selectable" initial={{ height: 0, opacity: 0 }} animate={{ height: "auto", opacity: 1 }} exit={{ height: 0, opacity: 0 }} transition={{ type: "spring", stiffness: 380, damping: 38, opacity: { duration: 0.18 } }}>
              {m.lines.slice(t.from, t.to).map((l) => l.text).join(" ")}
            </motion.p>
          )}
        </AnimatePresence>
      </div>
    </div>
  );
});

interface Fixed {
  from: string;
  to: string;
  line: number;
  /** In how many other places it stands. */
  more: number;
}
/** What follows from it: the same mistake is somewhere else, too, and it would be made again. */
function Fix({ m, fix, onClose }: { m: Meeting; fix: Fixed; onClose: () => void }) {
  const { settings, update } = useStore();
  const [more, setMore] = useState(fix.more);
  const name = isName(fix.to);
  const has = knows(settings, fix.to);
  const everywhere = () =>
    meetings.replace(m.id, fix.from, fix.to).then((n) => {
      setMore(0);
      say(`Corrected in ${n === 1 ? "one more place" : `${n} more places`}`);
    }, failed);
  // A name that was misheard is learned at once where somebody wants that, and can be taken back. Anything else is only offered.
  const [sure, setSure] = useState(!settings.dictation.learns || !name || has);
  useEffect(() => {
    if (sure) return;
    api.wasMisheard(fix.from, fix.to).then((yes) => {
      if (yes) update((s) => learn(s, fix.to, fix.from));
    }, () => {}).finally(() => setSure(true));
  }, []);
  const [knew] = useState(has);
  return (
    <motion.div className="fixes" initial={{ height: 0, opacity: 0 }} animate={{ height: "auto", opacity: 1 }} exit={{ height: 0, opacity: 0 }} transition={{ type: "spring", stiffness: 420, damping: 38, opacity: { duration: 0.16 } }}>
      <div>
        <span className="fixes-what">
          <s>{fix.from}</s> <b>{fix.to}</b>
        </span>
        {name && !knew && sure && (has ? (
          <span className="fixes-knows">
            <motion.svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
              <motion.path d="m3.4 8.5 3 3 6.2-6.800" initial={{ pathLength: 0 }} animate={{ pathLength: 1 }} transition={{ duration: 0.28, delay: 0.18 }} />
            </motion.svg>
            Learned. It is spelled right from now on.
            <button type="button" className="link" onClick={() => update((s) => unlearn(s, fix.to))}>
              Undo
            </button>
          </span>
        ) : (
          <Button quiet onClick={() => update((s) => learn(s, fix.to, fix.from))}>
            Remember this name
          </Button>
        ))}
        {more > 0 && <Button onClick={everywhere}>{more === 1 ? "Correct 1 more" : `Correct ${more} more`}</Button>}
        <button type="button" className="icon" aria-label="Close" onClick={onClose}>
          <Close size={14} />
        </button>
      </div>
    </motion.div>
  );
}

/** `show`: a line somebody was looking for. `more`: the rest is still being written down. */
export function Words({ m, scroll, query = "", show, more, edits = false, onEdit, tongue = null }: { m: Meeting; scroll: RefObject<HTMLDivElement | null>; query?: string; show?: { line: number }; more?: boolean; edits?: boolean; onEdit?: (on: boolean) => void; tongue?: Tongue | null }) {
  const playing = useCell(player, (p) => p.id === m.id && p.playing);
  const line = useCell(player, (p) => (p.id === m.id && p.playing ? p.line : -1));
  const box = useRef<HTMLDivElement>(null);
  const touched = useRef(-1e9);
  const [shown, setShown] = useState<number | null>(null);
  const all = useMemo(() => turnsOf(m.lines), [m.lines]);
  const cast = useMemo(() => castIn(m), [m.speakers]);
  const place = useMemo(() => new Map(m.speakers.map((s, i) => [s.id, i])), [m.speakers]);

  /** What was put right just now, and in which line. */
  const [fix, setFix] = useState<Fixed | null>(null);
  const line_ = useRef<(n: number, text: string) => void>(() => {});
  line_.current = async (n, text) => {
    const was = m.lines[n].text;
    await meetings.line(m.id, n, text).catch(failed);
    const one = fixIn(was, text);
    if (!one) return setFix(null);
    const more = await meetings.places(m.id, one.from).catch(() => 0);
    setFix(more || isName(one.to) ? { ...one, line: n, more } : null);
  };
  const [onLine] = useState(() => (n: number, text: string) => line_.current(n, text));
  const [turns] = useState(() => (on: boolean) => onEdit?.(on));
  useEffect(() => {
    const el = box.current;
    if (!edits || !el) return;
    // Somebody clicked a word twice: the cursor goes on where it was.
    const key = (e: KeyboardEvent) => e.key === "Escape" && !(e.target as HTMLElement).closest?.(".editable, dialog, .sheet") && onEdit?.(false);
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [edits]);
  // The first of them that is seen, so that those one looks at change at once.
  const seen = useMemo(() => {
    const top = scroll.current?.getBoundingClientRect().top ?? 0;
    const all = [...(box.current?.querySelectorAll(".go") ?? [])];
    return Math.max(0, all.findIndex((el) => el.getBoundingClientRect().bottom > top));
  }, [tongue?.name, tongue?.lines, tongue?.shows]);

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
        const fixed = fix && fix.line >= t.from && fix.line < t.to ? fix : null;
        const n = t.speaker === null ? -1 : (place.get(t.speaker) ?? -1);
        return (
          <Fragment key={t.from}>
          <Go
            m={m}
            t={t}
            who={cast[n] ?? SOMEONE}
            n={n}
            same={i > 0 && all[i - 1].speaker === t.speaker}
            now={line >= t.from && line < t.to ? line : -1}
            past={line >= t.to}
            query={query}
            shown={shown !== null && shown >= t.from && shown < t.to ? shown : null}
            edits={edits}
            onEdit={turns}
            onLine={onLine}
            tongue={tongue}
            nth={Math.max(0, Math.min(12, i - seen))}
          />
          <AnimatePresence initial={false}>{fixed && <Fix key={`${fixed.from}${fixed.to}`} m={m} fix={fixed} onClose={() => setFix(null)} />}</AnimatePresence>
          </Fragment>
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
