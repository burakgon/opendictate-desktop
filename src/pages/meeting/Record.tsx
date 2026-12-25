// The record of a meeting: a document in which everything can be changed where it stands, and
// every point leads to what was said.

import { Fragment, useEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { More, Play, Tick } from "../../components/icons";
import { cx, Editable, IconButton, Mark, MenuItem, Popover, Text, useSay } from "../../components/ui";
import { errorText, meetings, type Action, type Meeting, type Point, type Summary } from "../../lib/api";
import { clock } from "../../lib/format";
import { isEnter } from "../../lib/keys";
import { useLeaving } from "../../lib/leaving";
import { colour, coloursOf } from "../../lib/voices";
import { usePlayer } from "./player";

/** Where a statement stands in the record. */
type Section = "decisions" | "actions" | "questions" | number;

/** Lines that follow one another and were said by the same person read as one. */
function passages(meeting: Meeting, refs: number[]) {
  const out: { from: number; to: number }[] = [];
  for (const r of [...new Set(refs)].sort((a, b) => a - b)) {
    const l = meeting.lines[r];
    const last = out[out.length - 1];
    if (!l) continue;
    if (last && r - last.to <= 1 && meeting.lines[last.from].speaker === l.speaker) last.to = r;
    else out.push({ from: r, to: r });
  }
  return out;
}

/** What was said, below the statement it belongs to. */
function Evidence({ meeting, refs, onShow }: { meeting: Meeting; refs: number[]; onShow: (line: number) => void }) {
  const player = usePlayer();
  const colours = coloursOf(meeting.speakers);
  return (
    <div className="evidence">
      {passages(meeting, refs).map((q) => {
        const said = meeting.lines.slice(q.from, q.to + 1);
        const who = meeting.speakers.find((s) => s.id === said[0].speaker);
        const hue = who && colours.get(who.id);
        return (
          <blockquote key={q.from}>
            <Mark who={hue} />
            <p>
              <b style={{ color: colour(hue, "t") }}>{who ? (who.me ? "You" : who.label) : "Someone"}</b>{" "}
              {/* Not a button: those can't run on from one line to the next. */}
              <span role="button" tabIndex={0} title="Show in the transcript" onClick={() => onShow(q.from)} onKeyDown={(e) => isEnter(e) && onShow(q.from)}>
                {said.map((l) => l.text).join(" ")}
              </span>
            </p>
            {player.ready && (
              <IconButton className="less" label="Play" onClick={() => player.play(said[0].start, said[said.length - 1].end + 0.4)}>
                <Play />
              </IconButton>
            )}
          </blockquote>
        );
      })}
    </div>
  );
}

/** What stands beside a statement when there is no passage to show, and what that means. */
const ORIGIN = {
  notes: ["Notes", "This comes from your notes. The model named no passage where it was said."],
  unknown: ["No source", "The model named no passage that shows this. Check it before you rely on it."],
};

/** Where a statement comes from: who speaks there, and when. */
function Source({ meeting, refs, origin, open, onClick }: { meeting: Meeting; refs: number[]; origin?: Point["origin"]; open: boolean; onClick: () => void }) {
  const lines = refs.map((r) => meeting.lines[r]).filter(Boolean);
  if (!lines.length) {
    const [name, meaning] = (origin && ORIGIN[origin]) ?? [];
    return name ? (
      <span className="src none" title={meaning}>
        {name}
      </span>
    ) : null;
  }
  const colours = coloursOf(meeting.speakers);
  const who = [...new Set(lines.map((l) => colours.get(l.speaker ?? -1)))].slice(0, 3);
  return (
    <button type="button" className="src" aria-expanded={open} title={open ? "Hide what was said" : "What was said"} onClick={onClick}>
      <span className="bars">
        {who.map((w, i) => (
          <i key={i} data-ink={w === 0 ? "" : undefined} style={{ background: colour(w) }} />
        ))}
      </span>
      {clock(Math.min(...lines.map((l) => l.start)))}
    </button>
  );
}

/** A statement with its source. Pointing at it shows the place in the print; the source plays it. */
function Statement({
  meeting,
  refs,
  origin,
  className,
  onShow,
  children,
}: {
  meeting: Meeting;
  refs: number[];
  origin?: Point["origin"];
  className?: string;
  onShow: (line: number) => void;
  children: (source: ReactNode) => ReactNode;
}) {
  const player = usePlayer();
  const [open, setOpen] = useState(false);
  const toggle = () => {
    const [first] = passages(meeting, refs);
    if (open) player.pause();
    else if (player.ready && first) player.play(meeting.lines[first.from].start, meeting.lines[first.to].end + 0.4);
    setOpen(!open);
  };
  const hold = refs.length > 0 ? { onMouseEnter: () => player.point({ lines: refs }), onMouseLeave: () => player.point({}) } : {};
  return (
    <li className={className} {...hold}>
      {children(<Source meeting={meeting} refs={refs} origin={origin} open={open} onClick={toggle} />)}
      {open && <Evidence meeting={meeting} refs={refs} onShow={onShow} />}
    </li>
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
  useLeaving((over) => over && finish());
  useEffect(
    () => () => {
      if (text.current.trim()) finish();
    },
    [],
  );
  return (
    <li className="fresh-point">
      <input
        autoFocus
        aria-label="New point"
        onChange={(e) => void (text.current = e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Escape") {
            e.stopPropagation();
            text.current = "";
            finish();
          } else if (isEnter(e)) e.currentTarget.blur();
        }}
        // Unless it is another window that is in front now: then the user will be back.
        onBlur={(e) => document.activeElement !== e.currentTarget && finish()}
      />
    </li>
  );
}

/** Who a thing to do belongs to. */
function Owner({ meeting, owner, onChange }: { meeting: Meeting; owner: string | null; onChange: (name: string | null) => void }) {
  const [name, setName] = useState("");
  const colours = coloursOf(meeting.speakers);
  return (
    <Popover
      align="end"
      button={(props) => (
        <IconButton {...props} className="whose" label="Who does it?">
          <More />
        </IconButton>
      )}
    >
      {(close) => {
        const choose = (name: string | null) => {
          close();
          if (name !== owner) onChange(name);
        };
        return (
          <>
            {meeting.speakers.map((s) => (
              <button key={s.id} type="button" role="menuitemradio" aria-checked={s.label === owner} onClick={() => choose(s.label)}>
                <Mark who={colours.get(s.id)} />
                <span>{s.me && s.label === "Me" ? "You" : s.label}</span>
                {s.label === owner && <Tick />}
              </button>
            ))}
            {owner && <MenuItem onClick={() => choose(null)}>Nobody yet</MenuItem>}
            <form
              className="about"
              onSubmit={(e) => {
                e.preventDefault();
                if (name.trim()) choose(name.trim());
              }}
            >
              <Text value={name} placeholder="Another name" aria-label="Another name" onChange={(e) => setName(e.target.value)} />
            </form>
          </>
        );
      }}
    </Popover>
  );
}

export function Record({ meeting, change, onShow, arriving }: { meeting: Meeting; change: (f: (m: Meeting) => Meeting) => void; onShow: (line: number) => void; arriving: boolean }) {
  const say = useSay();
  const s = meeting.summary;
  // A place for a new point, while it is being written.
  const [fresh, setFresh] = useState<{ section: Section; at: number } | null>(null);
  if (!s) return null;
  const h = meeting.headings;
  const fixed = meeting.state !== "ready";
  const colours = coloursOf(meeting.speakers);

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

  const adding = (section: Section, at: number, owner: string | null = null) =>
    fresh?.section === section &&
    fresh.at === at && (
      <Fresh
        onDone={(v) => {
          setFresh(null);
          if (!v) return;
          const point = section === "actions" ? { task: v, owner, due: null, due_date: null, refs: [], done: false } : { text: v, refs: [] };
          save((x) => void (listOf(x, section) as unknown[]).splice(at, 0, point));
        }}
      />
    );

  const points = (list: Point[], section: Section, className = "points") => (
    <ul className={className}>
      {list.map((p, i) => (
        <Fragment key={`${i}:${p.refs.join()}`}>
          <Statement meeting={meeting} refs={p.refs} origin={p.origin} onShow={onShow}>
            {(source) => (
              <>
                {editable(section, i, p.text, "text")} {source}
              </>
            )}
          </Statement>
          {adding(section, i + 1)}
        </Fragment>
      ))}
    </ul>
  );

  /** What there is to do, by who does it. */
  const owners = [...new Set(s.actions.map((a) => a.owner))].map((owner) => ({ owner, tasks: s.actions.map((a, i) => ({ a, i })).filter((t) => t.a.owner === owner) }));
  const voiceOf = (owner: string | null) => meeting.speakers.find((p) => p.label === owner);
  const hueOf = (owner: string | null) => colours.get(voiceOf(owner)?.id ?? -1);
  // Where there is none, it can be filled in behind everything else: nothing moves when it is offered.
  const due = (value: string, i: number) => <span className="due">{text(value, "By when", (x, v) => void Object.assign(x.actions[i], { due: v || null, due_date: null }), "By when?")}</span>;
  const task = ({ a, i }: { a: Action; i: number }) => (
    <Fragment key={`${i}:${a.refs.join()}`}>
      <Statement meeting={meeting} refs={a.refs} origin={a.origin} onShow={onShow} className={cx("task", a.done && "done")}>
        {(source) => (
          <>
            <button type="button" className="check" role="checkbox" aria-checked={a.done} aria-label="Done" disabled={fixed} style={{ "--c": colour(hueOf(a.owner)) } as CSSProperties} onClick={() => tick(i, !a.done)}>
              <Tick />
            </button>
            <span>
              {editable("actions", i, a.task, "task")} {a.due && due(a.due, i)} {source} {!a.due && !fixed && due("", i)}
            </span>
            {!fixed && <Owner meeting={meeting} owner={a.owner} onChange={(name) => save((x) => void (x.actions[i].owner = name))} />}
          </>
        )}
      </Statement>
      {adding("actions", i + 1, a.owner)}
    </Fragment>
  );

  return (
    <div className={cx("cols selectable", fixed && "draft", arriving && "arriving")}>
      <div>
        <p className="lead">{text(s.overview, "Overview", (x, v) => void (x.overview = v))}</p>
        {s.decisions.length > 0 && (
          <section>
            <h2>{h.decisions}</h2>
            {points(s.decisions, "decisions")}
          </section>
        )}
        {s.topics.map((t, n) => (
          <section key={n}>
            <h2>{text(t.title, "Title", (x, v) => void (x.topics[n].title = v))}</h2>
            {points(t.points, n)}
          </section>
        ))}
      </div>
      {(s.actions.length > 0 || s.questions.length > 0) && (
        <aside>
          {s.actions.length > 0 && <h2>{h.actions}</h2>}
          {owners.map(({ owner, tasks }) => (
            <Fragment key={owner ?? ""}>
              {(owner || owners.length > 1) && (
                <h3>
                  <Mark who={hueOf(owner)} />
                  {owner ? (voiceOf(owner)?.me ? "You" : owner) : "Nobody yet"}
                </h3>
              )}
              <ul>{tasks.map(task)}</ul>
            </Fragment>
          ))}
          {s.questions.length > 0 && <h2>{h.questions}</h2>}
          {s.questions.length > 0 && points(s.questions, "questions", "open")}
        </aside>
      )}
    </div>
  );
}
