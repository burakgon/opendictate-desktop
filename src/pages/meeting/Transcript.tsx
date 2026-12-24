import { useEffect, useMemo, useRef, useState } from "react";
import { Marked } from "../../components/Sheet";
import { Popover, cx } from "../../components/ui";
import type { Line, Meeting } from "../../lib/api";
import { clock } from "../../lib/format";
import { PersonMenu } from "./People";
import { usePlayer, usePosition } from "./player";

interface Turn {
  speaker: number | null;
  from: number;
  to: number;
}

/** What one person says until the next one speaks, in pieces that are not too long to read. */
function turns(lines: Line[]): Turn[] {
  const out: Turn[] = [];
  lines.forEach((l, i) => {
    const last = out[out.length - 1];
    const before = lines[i - 1];
    if (last && last.speaker === l.speaker && l.start - before.end < 4 && l.start - lines[last.from].start < 75) last.to = i + 1;
    else out.push({ speaker: l.speaker, from: i, to: i + 1 });
  });
  return out;
}

export function Transcript({ meeting, query = "", show, live }: { meeting: Meeting; query?: string; show?: number; live?: boolean }) {
  const { lines, speakers } = meeting;
  const player = usePlayer();
  const all = useMemo(() => turns(lines), [lines]);
  const people = useMemo(() => new Map(speakers.map((s) => [s.id, s])), [speakers]);
  const current = usePosition((secs) => {
    if (!player.ready || secs === 0) return -1;
    return lines.findIndex((l) => secs >= l.start - 0.05 && secs < l.end + 0.3);
  });
  const root = useRef<HTMLDivElement>(null);
  const [lit, setLit] = useState<number | null>(null);

  // Goes to the line someone was looking for.
  useEffect(() => {
    if (show === undefined) return;
    root.current?.querySelector(`[data-line="${show}"]`)?.scrollIntoView({ block: "center" });
    setLit(show);
    const off = window.setTimeout(() => setLit(null), 2500);
    return () => window.clearTimeout(off);
  }, [show]);

  // Follows what is played, unless the user is elsewhere in the text.
  useEffect(() => {
    if (current < 0 || !player.playing) return;
    const el = root.current?.querySelector(`[data-line="${current}"]`);
    const box = el?.getBoundingClientRect();
    if (box && box.top > window.innerHeight - 140 && box.top < window.innerHeight + 260) el?.scrollIntoView({ block: "center", behavior: "smooth" });
  }, [current, player.playing]);

  const words = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  return (
    <div ref={root} className="text-read">
      {all.map((t, n) => {
        const person = t.speaker === null ? null : (people.get(t.speaker) ?? null);
        const said = lines.slice(t.from, t.to);
        const same = n > 0 && all[n - 1].speaker === t.speaker;
        return (
          <div key={t.from} className={cx("entry group", same ? "pt-1" : "pt-3.5 first:pt-0")}>
            <div className="aside flex items-baseline justify-end gap-2 text-base leading-[24px]">
              <Popover
                className="w-[290px]"
                button={(props) => (
                  <button
                    {...props}
                    type="button"
                    className={cx(
                      "min-w-0 truncate font-medium hover:text-link",
                      person && !person.known && !person.me && "text-ink-2",
                      // The name is there already, but this passage may still be someone else's.
                      same && "opacity-0 focus-visible:opacity-100 group-hover:opacity-100 aria-expanded:opacity-100",
                    )}
                  >
                    {person ? (person.me ? "You" : person.label) : "Unclear"}
                  </button>
                )}
              >
                {(close) => <PersonMenu meeting={meeting} person={person} turn={[t.from, t.to]} close={close} />}
              </Popover>
              <button
                type="button"
                className="shrink-0 tabular-nums text-ink-3 enabled:hover:text-link"
                disabled={!player.ready}
                title={player.ready ? "Play from here" : undefined}
                onClick={() => player.play(said[0].start)}
              >
                {clock(said[0].start)}
              </button>
            </div>
            <div className="main selectable">
              {said.map((l, i) => {
                const at = t.from + i;
                const hit = words.some((w) => l.text.toLowerCase().includes(w));
                return (
                  <span key={at} data-line={at} data-hit={hit ? "" : undefined} className={cx("rounded-[2px]", (at === current || at === lit) && "bg-accent/15")}>
                    {words.length ? <Marked text={l.text} query={query} /> : l.text}{" "}
                  </span>
                );
              })}
              {live && t.to === lines.length && <span className="caret" />}
            </div>
          </div>
        );
      })}
    </div>
  );
}
