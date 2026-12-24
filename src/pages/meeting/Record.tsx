// The record of a meeting: a document in which everything can be changed where it stands, and
// every point leads to what was said.

import { useEffect, useRef, useState, type ReactNode } from "react";
import { Editable, Entry, Heading, cx, useSay } from "../../components/ui";
import { errorText, meetings, type Action, type Meeting, type Point, type Summary } from "../../lib/api";
import { clock } from "../../lib/format";
import { isEnter } from "../../lib/keys";
import { usePlayer } from "./player";

/** Where a statement stands in the record. */
type Section = "decisions" | "actions" | "questions" | number;

/** What was said, below the statement it belongs to. */
function Evidence({ meeting, refs, onShow }: { meeting: Meeting; refs: number[]; onShow: (line: number) => void }) {
  const player = usePlayer();
  // Neighbouring lines of the same person read as one.
  const quotes: { from: number; to: number }[] = [];
  for (const r of [...new Set(refs)].sort((a, b) => a - b)) {
    const l = meeting.lines[r];
    const last = quotes[quotes.length - 1];
    if (!l) continue;
    if (last && r - last.to <= 1 && meeting.lines[last.from].speaker === l.speaker) last.to = r;
    else quotes.push({ from: r, to: r });
  }
  return (
    <div className="mb-2 mt-0.5">
      {quotes.map((q) => {
        const said = meeting.lines.slice(q.from, q.to + 1);
        const who = meeting.speakers.find((s) => s.id === said[0].speaker);
        return (
          <Entry
            key={q.from}
            className="py-0.5 text-ink-2 [&>.aside]:text-base"
            who={<span className="font-normal">{who ? (who.me ? "You" : who.label) : ""}</span>}
            when={clock(said[0].start)}
            whenTitle={player.ready ? "Play" : "Show in the transcript"}
            onWhen={() => (player.ready ? player.play(said[0].start, said[said.length - 1].end + 0.4) : onShow(q.from))}
          >
            <button type="button" className="text-left hover:text-ink" title="Show in the transcript" onClick={() => onShow(q.from)}>
              “{said.map((l) => l.text).join(" ")}”
            </button>
          </Entry>
        );
      })}
    </div>
  );
}

/** What stands in the margin when there is no passage to show, and what that means. */
const ORIGIN = {
  notes: ["notes", "This comes from your notes. The model named no passage where it was said."],
  unknown: ["no source", "The model named no passage that shows this. Check it before you rely on it."],
};

function Statement({
  meeting,
  refs,
  origin,
  who,
  children,
  onShow,
}: {
  meeting: Meeting;
  refs: number[];
  origin?: Point["origin"];
  who?: ReactNode;
  children: ReactNode;
  onShow: (line: number) => void;
}) {
  const [open, setOpen] = useState(false);
  const first = refs.length ? meeting.lines[Math.min(...refs)] : undefined;
  const [mark, meaning] = (origin && ORIGIN[origin]) ?? [];
  return (
    <>
      <Entry
        className="py-[5px] text-read [&>.aside]:pt-px [&>.aside]:text-base [&>.aside]:leading-[23px]"
        who={who}
        when={first ? clock(first.start) : mark}
        whenTitle={first ? (open ? "Hide what was said" : "What was said") : meaning}
        onWhen={first && (() => setOpen(!open))}
      >
        {children}
      </Entry>
      {open && <Evidence meeting={meeting} refs={refs} onShow={onShow} />}
    </>
  );
}

/** A place for a new point. What is in it when it is left, one way or another, is kept. */
function Fresh({ onDone }: { onDone: (text: string) => void }) {
  const text = useRef("");
  const done = useRef(onDone);
  done.current = onDone;
  const finish = () => {
    const v = text.current.trim();
    text.current = "";
    done.current(v);
  };
  useEffect(
    () => () => {
      if (text.current.trim()) finish();
    },
    [],
  );
  return (
    <Entry className="py-[5px] text-read">
      <input
        autoFocus
        className="bare w-full"
        aria-label="New point"
        onChange={(e) => void (text.current = e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Escape") {
            e.stopPropagation();
            text.current = "";
            finish();
          } else if (isEnter(e)) e.currentTarget.blur();
        }}
        onBlur={(e) => {
          // Another app is in front now, and nothing has been written yet: the user will be back.
          if (document.activeElement === e.currentTarget && !text.current.trim()) return;
          finish();
        }}
      />
    </Entry>
  );
}

export function Record({ meeting, change, onShow }: { meeting: Meeting; change: (f: (m: Meeting) => Meeting) => void; onShow: (line: number) => void }) {
  const say = useSay();
  const s = meeting.summary;
  // A place for a new point, while it is being written.
  const [fresh, setFresh] = useState<{ section: Section; at: number } | null>(null);
  if (!s) return null;
  const h = meeting.headings;
  const fixed = meeting.state !== "ready";

  const save = (f: (s: Summary) => void) => {
    const next = structuredClone(s);
    f(next);
    next.topics = next.topics.filter((t) => t.title || t.points.length);
    change((m) => ({ ...m, summary: next, edited: true }));
    meetings.record(meeting.id, next).catch((e) => say(errorText(e), true));
  };
  const tick = (index: number, done: boolean) => {
    change((m) => ({ ...m, summary: m.summary && { ...m.summary, actions: m.summary.actions.map((a, i) => (i === index ? { ...a, done } : a)) } }));
    meetings.action(meeting.id, index, done).catch((e) => say(errorText(e), true));
  };
  const listOf = (x: Summary, section: Section): Point[] | Action[] => (typeof section === "number" ? x.topics[section].points : x[section]);

  /** Text in the record: editable, unless it is being written at the moment. */
  const text = (value: string, label: string, set: (s: Summary, v: string) => void, hint?: string) =>
    fixed ? <span>{value}</span> : <Editable value={value} label={label} hint={hint} onChange={(v) => save((x) => set(x, v))} />;

  /** A statement whose text can be changed. Emptied, it is gone; Enter begins another one. */
  const editable = (section: Section, i: number, value: string, field: "text" | "task") =>
    fixed ? (
      <span>{value}</span>
    ) : (
      <span
        onKeyDown={(e) => {
          if (isEnter(e)) window.setTimeout(() => setFresh({ section, at: i + 1 }), 0);
        }}
      >
        <Editable
          value={value}
          label={field === "task" ? "Task" : "Point"}
          onChange={(v) =>
            save((x) => {
              const list = listOf(x, section) as unknown as Record<string, unknown>[];
              // Whoever changes a statement stands for it.
              if (v) list[i] = { ...list[i], [field]: v, origin: undefined };
              else list.splice(i, 1);
            })
          }
        />
      </span>
    );

  const adding = (section: Section, at: number) =>
    fresh?.section === section &&
    fresh.at === at && (
      <Fresh
        onDone={(v) => {
          setFresh(null);
          if (!v) return;
          const point = section === "actions" ? { task: v, owner: null, due: null, due_date: null, refs: [], done: false } : { text: v, refs: [] };
          save((x) => void (listOf(x, section) as unknown[]).splice(at, 0, point));
        }}
      />
    );

  const points = (list: Point[], section: Section) => (
    <>
      {list.map((p, i) => (
        <div key={`${i}:${p.refs.join()}`}>
          <Statement meeting={meeting} refs={p.refs} origin={p.origin} onShow={onShow}>
            {editable(section, i, p.text, "text")}
          </Statement>
          {adding(section, i + 1)}
        </div>
      ))}
    </>
  );

  return (
    <div className={cx("selectable", fixed && "opacity-70")}>
      <Entry className="text-read">{text(s.overview, "Overview", (x, v) => void (x.overview = v))}</Entry>

      {s.decisions.length > 0 && (
        <section>
          <Heading className="mb-1 mt-7">{h.decisions}</Heading>
          {points(s.decisions, "decisions")}
        </section>
      )}

      {s.actions.length > 0 && (
        <section>
          <Heading className="mb-1 mt-7">{h.actions}</Heading>
          {s.actions.map((a, i) => (
            <div key={`${i}:${a.refs.join()}`}>
              <Statement
                meeting={meeting}
                refs={a.refs}
                origin={a.origin}
                onShow={onShow}
                who={text(a.owner ?? "", "Who does it", (x, v) => void (x.actions[i].owner = v || null), "Who?")}
              >
                <span className={cx("flex items-start gap-2.5", a.done && "text-ink-3")}>
                  <input type="checkbox" className="mt-[5px]" aria-label="Done" checked={a.done} disabled={fixed} onChange={(e) => tick(i, e.target.checked)} />
                  <span className={cx(a.done && "line-through decoration-ink-3")}>
                    {editable("actions", i, a.task, "task")}
                    <span className="text-ink-2">
                      {a.due ? ", " : " "}
                      {text(a.due ?? "", "By when", (x, v) => void Object.assign(x.actions[i], { due: v || null, due_date: null }), "By when?")}
                    </span>
                  </span>
                </span>
              </Statement>
              {adding("actions", i + 1)}
            </div>
          ))}
        </section>
      )}

      {s.topics.map((t, n) => (
        <section key={n}>
          <Heading className="mb-1 mt-7">{text(t.title, "Title", (x, v) => void (x.topics[n].title = v))}</Heading>
          {points(t.points, n)}
        </section>
      ))}

      {s.questions.length > 0 && (
        <section>
          <Heading className="mb-1 mt-7">{h.questions}</Heading>
          {points(s.questions, "questions")}
        </section>
      )}
    </div>
  );
}
