// What came out of a meeting: a document in which everything can be changed where it stands, and
// every point leads to what was said.

import { AnimatePresence, motion } from "motion/react";
import { Fragment, useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { Answer, withoutMarks, type Ref } from "../../components/Answer";
import { Avatar } from "../../components/Avatar";
import { Close, Copy, Down, More, Plus, Tick, Trash } from "../../components/icons";
import { Comes, Copied, Fits, Swap, useMoment } from "../../components/parts";
import { PlayIcon } from "../../components/PlayIcon";
import { cx, Editable, firstOf, IconButton, MenuItem, MenuLine, Popover, Text, useGrows } from "../../components/ui";
import { api, meetings, type Action, type Meeting, type Point, type Summary as Record_ } from "../../lib/api";
import { clock, until } from "../../lib/format";
import { isEnter } from "../../lib/keys";
import { useLeaving } from "../../lib/leaving";
import { rise } from "../../lib/move";
import { castOf, colourOf, inkOf, SOMEONE, YOU, type Cast } from "../../lib/people";
import { pause, player, points, seek } from "../../lib/player";
import { failed } from "../../lib/say";
import { castIn } from "../../lib/sound";

export type Change = (f: (m: Meeting) => Meeting) => void;
/** Where a statement stands in the record. */
type Section = "decisions" | "actions" | "questions" | number;

/** Lines that follow one another and were said by the same person read as one. */
function passages(m: Meeting, refs: number[]) {
  const out: { from: number; to: number }[] = [];
  for (const r of [...new Set(refs)].sort((a, b) => a - b)) {
    const l = m.lines[r];
    const last = out[out.length - 1];
    if (!l) continue;
    if (last && r - last.to <= 1 && m.lines[last.from].speaker === l.speaker) last.to = r;
    else out.push({ from: r, to: r });
  }
  return out;
}

/** What stands beside a statement when there is no passage to show, and what that means. */
const ORIGIN = {
  notes: ["Your notes", "This comes from your notes. The model named no passage where it was said."],
  unknown: ["No source", "The model named no passage that shows this. Check it before you rely on it."],
};

/** What was said, below the statement it belongs to. */
function Quotes({ m, cast, refs, onShow }: { m: Meeting; cast: Cast[]; refs: number[]; onShow: (line: number) => void }) {
  return (
    <div className="quotes">
      {passages(m, refs).map((q) => {
        const said = m.lines.slice(q.from, q.to + 1);
        const who = cast[m.speakers.findIndex((s) => s.id === said[0].speaker)] ?? SOMEONE;
        return (
          <button key={q.from} type="button" title="Show in the transcript" onClick={() => onShow(q.from)}>
            <Avatar who={who} size={20} />
            <span>
              <b style={{ color: inkOf(who.hue) }}>{who.name}</b> {said.map((l) => l.text).join(" ")}
            </span>
          </button>
        );
      })}
    </div>
  );
}

/** A statement, and the moment it was said at. That plays it, and shows the words. */
function Statement({ m, cast, refs, origin, className, onShow, before, after, children }: { m: Meeting; cast: Cast[]; refs: number[]; origin?: Point["origin"]; className: string; onShow: (line: number) => void; before?: ReactNode; after?: ReactNode; children: ReactNode }) {
  const p = player.use();
  const [open, setOpen] = useState(false);
  const all = useMemo(() => passages(m, refs), [m.lines, refs.join()]);
  const lines = all.flatMap((q) => m.lines.slice(q.from, q.to + 1));
  const start = lines.length ? m.lines[all[0].from].start : 0;
  const here = p.playing && p.from === start && lines.length > 0;
  const none = origin && !lines.length ? ORIGIN[origin] : null;
  const toggle = () => {
    if (here) pause();
    else if (!open && m.sound) seek(start, true, m.lines[all[0].to].end + 0.4);
    setOpen(!open);
  };
  return (
    <>
      <div className={cx(className, open && "open")} {...points(lines.length ? { from: start, to: Math.max(...lines.map((l) => l.end)) } : null)}>
        {before}
        <span className="what">{children}</span>
        {after}
        {lines.length > 0 && (
          <button type="button" className="from" aria-expanded={open} title={open ? "Hide what was said" : "What was said"} onClick={toggle}>
            {m.sound && <PlayIcon playing={here} size={11} />}
            {clock(start)}
          </button>
        )}
        {none && (
          <span className="from none" title={none[1]}>
            {none[0]}
          </span>
        )}
      </div>
      <Fits>
        {open && (
          <Comes>
            <motion.div initial={{ opacity: 0 }} animate={{ opacity: 1 }} transition={{ duration: 0.22 }}>
              <Quotes m={m} cast={cast} refs={refs} onShow={onShow} />
            </motion.div>
          </Comes>
        )}
      </Fits>
    </>
  );
}

/** A place for a new point. What is in it when it is left, one way or another, is kept. */
function Fresh({ task, onDone }: { task?: boolean; onDone: (text: string) => void }) {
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
    <li className={task ? "todo fresh" : "said fresh"}>
      {task && <span className="ring" />}
      <input
        autoFocus
        aria-label={task ? "New to-do" : "New point"}
        placeholder={task ? "What is to be done?" : "New point"}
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

function Ring({ done, fixed, onClick }: { done: boolean; fixed: boolean; onClick: () => void }) {
  return (
    <motion.button type="button" className="ring" role="checkbox" aria-checked={done} aria-label="Done" disabled={fixed} initial={false} animate={done ? { scale: [1, 0.8, 1.1, 1] } : { scale: 1 }} transition={{ duration: 0.36 }} onClick={onClick}>
      <svg viewBox="0 0 18 18" fill="none" aria-hidden="true">
        <motion.path
          d="M5 9.4 7.8 12.1 13 6.4"
          initial={false}
          animate={{ pathLength: done ? 1 : 0, opacity: done ? 1 : 0 }}
          transition={{ pathLength: { duration: 0.24, delay: done ? 0.1 : 0, ease: "easeOut" }, opacity: { duration: 0.05, delay: done ? 0.1 : 0.12 } }}
          stroke="currentColor"
          strokeWidth="1.9"
          strokeLinecap="round"
          strokeLinejoin="round"
        />
      </svg>
    </motion.button>
  );
}

/** Who a thing to do belongs to, and getting rid of it. */
function Owner({ m, cast, owner, onChange, onDelete }: { m: Meeting; cast: Cast[]; owner: string | null; onChange: (name: string | null) => void; onDelete: () => void }) {
  const [name, setName] = useState("");
  const people = m.speakers.map((s, i) => ({ label: s.label, who: cast[i] }));
  // Also when they only listened, or when nobody knows which voice is theirs.
  if (!cast.some((c) => c.me)) people.unshift({ label: m.me ?? "Me", who: YOU });
  return (
    <Popover
      className="names-it"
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
          <form
            onSubmit={(e) => {
              e.preventDefault();
              if (name.trim()) choose(name.trim());
            }}
          >
            <p className="hint">Who does it?</p>
            {people.map(({ label, who }, i) => (
              <button key={i} type="button" role="menuitemradio" aria-checked={label === owner} onClick={() => choose(label)}>
                <Avatar who={who} size={20} />
                <span>{who.name}</span>
                {label === owner && <Tick size={14} />}
              </button>
            ))}
            {owner && (
              <button type="button" role="menuitem" onClick={() => choose(null)}>
                <Avatar who={SOMEONE} size={20} />
                <span>Nobody yet</span>
              </button>
            )}
            <Text value={name} placeholder="Another name" aria-label="Another name" onChange={(e) => setName(e.target.value)} />
            <MenuLine />
            <MenuItem
              bad
              icon={<Trash />}
              onClick={() => {
                close();
                onDelete();
              }}
            >
              Delete this to-do
            </MenuItem>
          </form>
        );
      }}
    </Popover>
  );
}

/** What has no room fades out. */
const cuts = (el: HTMLElement | null) => {
  const text = el?.firstElementChild;
  if (text) el.toggleAttribute("data-cut", text.scrollWidth > text.clientWidth + 1);
};
/** Whether something is due in the next two days, or was already. */
const soon = (date: string | null) => !!date && Date.parse(`${date}T00:00`) < new Date(Date.now()).setHours(0, 0, 0, 0) + 3 * 86_400_000;

/** The sooner, the higher. What has no date stays behind what it was written down after. */
function inOrder(actions: Action[]): { a: Action; i: number }[] {
  let last = "";
  const keyed = actions.map((a, i) => {
    if (a.due_date) last = a.due_date;
    return { a, i, key: last };
  });
  return keyed.sort((x, y) => (x.key < y.key ? -1 : x.key > y.key ? 1 : x.i - y.i));
}

const FEW = 3;

export function Summary({ m, change, onShow, children }: { m: Meeting; change: Change; onShow: (line: number) => void; children?: ReactNode }) {
  const s = m.summary;
  // A place for a new point, while it is being written.
  const [fresh, setFresh] = useState<{ section: Section; at: number; owner?: string | null } | null>(null);
  const [all, setAll] = useState(false);
  const cast = useMemo(() => castIn(m), [m.speakers]);
  const placeOf = (owner: string | null) => m.speakers.findIndex((p) => p.label === owner);
  /** Also those who weren't there, and the user when they only listened. */
  const castFor = (owner: string | null): Cast => {
    if (owner === null) return { ...SOMEONE, name: "Nobody yet" };
    return cast[placeOf(owner)] ?? (owner === m.me || owner === "Me" ? YOU : castOf([...m.speakers, { label: owner, known: true, me: false }])[m.speakers.length]);
  };
  const owners = [...new Set((s?.actions ?? []).map((a) => a.owner))].sort((a, b) => Number(castFor(b).me) - Number(castFor(a).me) || Number(a === null) - Number(b === null));
  if (!s) return null;
  const h = m.headings;
  const fixed = m.state !== "ready";

  const save = (f: (s: Record_) => void) => {
    const next = structuredClone(s);
    f(next);
    next.topics = next.topics.filter((t) => t.title || t.points.length);
    change((x) => ({ ...x, summary: next, edited: true }));
    meetings.record(m.id, next).catch(failed);
  };
  const tick = (index: number, done: boolean) => {
    change((x) => ({ ...x, summary: x.summary && { ...x.summary, actions: x.summary.actions.map((a, i) => (i === index ? { ...a, done } : a)) } }));
    meetings.action(m.id, index, done).catch(failed);
  };
  const listOf = (x: Record_, section: Section): Point[] | Action[] => (typeof section === "number" ? x.topics[section].points : x[section]);

  /** Text in the record: editable, unless it is being written at the moment. */
  const text = (value: string, label: string, set: (s: Record_, v: string) => void, hint?: string) => (fixed ? <span>{value}</span> : <Editable value={value} label={label} hint={hint} onChange={(v) => save((x) => set(x, v))} />);

  /** A statement whose text can be changed. Emptied, it is gone; Enter begins another one. */
  const editable = (section: Section, i: number, value: string, field: "text" | "task") => {
    if (fixed) {
      const [head, rest] = firstOf(value);
      return field === "task" ? (
        <span>{value}</span>
      ) : (
        <span>
          {head} {rest && <i>{rest}</i>}
        </span>
      );
    }
    return (
      <span
        onKeyDown={(e) => {
          if (!isEnter(e)) return;
          const whose = section === "actions" ? s.actions[i].owner : undefined;
          const at = section === "actions" ? Math.max(...s.actions.map((a, k) => (a.owner === whose ? k : 0))) + 1 : i + 1;
          window.setTimeout(() => begin(section, at, whose), 0);
        }}
      >
        <Editable
          value={value}
          eased={field === "text"}
          label={field === "task" ? "To-do" : "Point"}
          onChange={(v) =>
            save((x) => {
              const list = listOf(x, section) as unknown as { [k: string]: unknown }[];
              // Whoever changes a statement stands for it.
              if (v) list[i] = { ...list[i], [field]: v, origin: undefined };
              else list.splice(i, 1);
            })
          }
        />
      </span>
    );
  };

  const begin = (section: Section, at: number, owner?: string | null) => {
    // It wouldn't be seen among those that are folded away.
    if (section === "decisions") setAll(true);
    setFresh({ section, at, owner });
  };
  const adding = (section: Section, at: number, owner?: string | null) =>
    fresh?.section === section &&
    fresh.at === at &&
    fresh.owner === owner && (
      <Fresh
        key={`${section}:${at}`}
        task={section === "actions"}
        onDone={(v) => {
          setFresh(null);
          if (!v) return;
          const point = section === "actions" ? { task: v, owner: owner ?? null, due: null, due_date: null, refs: [], done: false } : { text: v, refs: [] };
          save((x) => void (listOf(x, section) as unknown[]).splice(at, 0, point));
        }}
      />
    );
  /** At the end of a list, for those who point at it. */
  const add = (section: Section, at: number) =>
    !fixed && (
      <button type="button" className="add-one" aria-label="Add" title="Add" onClick={() => begin(section, at)}>
        <Plus size={14} />
      </button>
    );

  const statements = (list: Point[], section: Section, few = Infinity) => (
    <ul>
      {!list.length && adding(section, 0)}
      {list.slice(0, few).map((p, i) => (
        <Fragment key={`${i}:${p.refs.join()}`}>
          <motion.li {...rise(i < FEW ? 0 : Math.min(8, i - FEW))}>
            <Statement m={m} cast={cast} refs={p.refs} origin={p.origin} className="said" onShow={onShow}>
              {editable(section, i, p.text, "text")}
            </Statement>
          </motion.li>
          {adding(section, i + 1)}
        </Fragment>
      ))}
    </ul>
  );

  // Where there is none, it can be filled in: nothing moves when it is offered.
  const due = (a: Action, i: number) => (
    <span ref={cuts} className={cx("due", !a.done && soon(a.due_date) && "soon", !a.due && "asks")} title={a.due ?? undefined}>
      {text(until(a.due_date, a.due), "By when", (x, v) => void Object.assign(x.actions[i], { due: v || null, due_date: null }), "By when?")}
    </span>
  );
  const open = s.actions.filter((a) => !a.done).length;
  const more = s.decisions.length - FEW;
  let n = 0;
  return (
    <>
      {(s.overview || !fixed) && (
        <motion.p className="gist selectable" {...rise(n++)}>
          {text(s.overview, "Overview", (x, v) => void (x.overview = v), "What was it about?")}
        </motion.p>
      )}
      {children}

      {s.actions.length > 0 && (
        <motion.section {...rise(n++)}>
          <h2>
            {h.actions}
            <small>
              <Swap text={open ? String(open) : "All done"} />
            </small>
          </h2>
          {/* Everybody once, and what they have to do beside it. */}
          {owners.map((o) => {
            const c = castFor(o);
            const place = placeOf(o);
            const own = inOrder(s.actions).filter((x) => x.a.owner === o);
            const last = Math.max(...own.map((x) => x.i)) + 1;
            return (
              <div key={o ?? ""} className="of-one-person" style={{ "--who": colourOf(c.hue), "--of": inkOf(c.hue) } as CSSProperties}>
                <span className="whose-name" {...points(place < 0 ? null : { who: place })}>
                  <Avatar who={c} size={22} />
                  <Swap text={c.name} />
                  {!fixed && (
                    <button type="button" className="add-one" aria-label={`Add a to-do for ${c.name}`} title="Add" onClick={() => begin("actions", last, o)}>
                      <Plus size={14} />
                    </button>
                  )}
                </span>
                <Fits>
                  <ul>
                    {own.map(({ a, i }) => (
                      <li key={`${i}:${a.refs.join()}`}>
                        <Statement
                          m={m}
                          cast={cast}
                          refs={a.refs}
                          origin={a.origin}
                          className={cx("todo", a.done && "is")}
                          onShow={onShow}
                          before={<Ring done={a.done} fixed={fixed} onClick={() => tick(i, !a.done)} />}
                          after={
                            <>
                              {(a.due || !fixed) && due(a, i)}
                              {!fixed && <Owner m={m} cast={cast} owner={a.owner} onChange={(name) => save((x) => void (x.actions[i].owner = name))} onDelete={() => save((x) => void x.actions.splice(i, 1))} />}
                            </>
                          }
                        >
                          {editable("actions", i, a.task, "task")}
                        </Statement>
                      </li>
                    ))}
                    {adding("actions", last, o)}
                  </ul>
                </Fits>
              </div>
            );
          })}
        </motion.section>
      )}

      {s.decisions.length > 0 && (
        <motion.section {...rise(n++)}>
          <h2>
            {h.decisions}
            {(all || more < 2) && add("decisions", s.decisions.length)}
          </h2>
          <Fits>
            {statements(s.decisions, "decisions", all || more < 2 ? Infinity : FEW)}
            {!all && more > 1 && (
              <button type="button" className="more" onClick={() => setAll(true)}>
                Show {more} more <Down size={14} />
              </button>
            )}
          </Fits>
        </motion.section>
      )}

      {s.questions.length > 0 && (
        <motion.section {...rise(n++)}>
          <h2>
            {h.questions}
            {add("questions", s.questions.length)}
          </h2>
          {statements(s.questions, "questions")}
        </motion.section>
      )}

      {s.topics.map((t, k) => (
        <motion.section key={k} {...rise(n++)}>
          <h2>
            {text(t.title, "Title", (x, v) => void (x.topics[k].title = v), "Topic")}
            {add(k, t.points.length)}
          </h2>
          {statements(t.points, k)}
        </motion.section>
      ))}
    </>
  );
}

// What the user asked about it -------------------------------------------------------------------

export const IDEAS = [
  { name: "Write a follow-up e-mail", ask: "Write a follow-up e-mail to everyone who took part, in the language of the meeting." },
  { name: "What did I promise?", ask: "What did I promise to do, and by when?" },
  { name: "Where did we disagree?", ask: "Where did people disagree, and how was it settled?" },
];
/** `[12]` in an answer about one meeting is the twelfth line of its transcript. */
export const refIn = (m: Meeting, n: number, onShow: (line: number) => void): Ref | null => (m.lines[n - 1] ? { at: m.lines[n - 1].start, title: "Show in the transcript", go: () => onShow(n - 1) } : null);
export const nameOf = (question: string) => IDEAS.find((x) => x.ask === question)?.name ?? question;

function AskedOne({ m, i, onShow }: { m: Meeting; i: number; onShow: (line: number) => void }) {
  const a = m.asked[i];
  const [is, set] = useMoment();
  return (
    <motion.li className="asked" initial={{ opacity: 0, y: 10 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, transition: { duration: 0.1 } }}>
      <header>
        <b>{nameOf(a.question)}</b>
        <IconButton label="Copy the answer" title="Copy" onClick={() => api.copy(withoutMarks(a.answer)).then(set, failed)}>
          <Copied is={is}>
            <Copy />
          </Copied>
        </IconButton>
        <IconButton label="Delete the answer" title="Delete" onClick={() => meetings.forgetAnswer(m.id, i).catch(failed)}>
          <Close />
        </IconButton>
      </header>
      <div className="says-so selectable">
        <Answer text={a.answer} refOf={(n) => refIn(m, n, onShow)} />
      </div>
    </motion.li>
  );
}
export function Asked({ m, onShow }: { m: Meeting; onShow: (line: number) => void }) {
  if (!m.asked.length) return null;
  return (
    <div className="you-asked">
      <ul className="asks">
        <AnimatePresence initial={false}>
          {m.asked.map((a, i) => (
            <AskedOne key={`${i}:${a.question}`} m={m} i={i} onShow={onShow} />
          ))}
        </AnimatePresence>
      </ul>
    </div>
  );
}

// What the user wrote down ------------------------------------------------------------------------

/** Saved shortly after the last key. */
/** When a recording ends, and when its summary is there, another field takes over. Whoever is
 *  typing just then types on: it gets what isn't saved yet, and the cursor. */
const unsaved = new Map<string, string>();
let cursor: { id: string; from: number; to: number; at: number } | null = null;

export function Notes({ m, change, live }: { m: Meeting; change: Change; live?: boolean }) {
  const [text, setText] = useState(() => unsaved.get(m.id) ?? m.notes);
  const field = useGrows(text);
  const timer = useRef<number | undefined>(undefined);
  const latest = useRef(text);
  const keep = (el: HTMLTextAreaElement) => void (cursor = { id: m.id, from: el.selectionStart, to: el.selectionEnd, at: performance.now() });
  useLayoutEffect(() => {
    const el = field.current;
    if (el && cursor?.id === m.id && performance.now() - cursor.at < 600) {
      el.focus({ preventScroll: true });
      el.setSelectionRange(cursor.from, cursor.to);
    }
    cursor = null;
    return () => void (el && document.activeElement === el && keep(el));
  }, []);
  const save = () => {
    window.clearTimeout(timer.current);
    if (timer.current === undefined) return;
    timer.current = undefined;
    const notes = latest.current;
    unsaved.delete(m.id);
    change((x) => ({ ...x, notes }));
    return meetings.notes(m.id, notes).catch(failed);
  };
  const leave = useRef(save);
  leave.current = save;
  useEffect(() => () => void leave.current(), []);
  useLeaving(save);
  return (
    <textarea
      ref={field}
      className={cx("notes", live && "tall")}
      rows={1}
      autoFocus={live}
      aria-label="Your notes"
      spellCheck={false}
      value={text}
      placeholder={live ? "Write down what matters to you. The summary gives it more weight." : "Add a note…"}
      onChange={(e) => {
        setText(e.target.value);
        latest.current = e.target.value;
        unsaved.set(m.id, e.target.value);
        window.clearTimeout(timer.current);
        timer.current = window.setTimeout(save, 600);
      }}
      onBlur={(e) => {
        // What is on its way out can't have the focus any more.
        if (e.currentTarget.closest("[inert]")) keep(e.currentTarget);
        save();
      }}
    />
  );
}
