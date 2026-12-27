// One place to find everything, and to ask: about one meeting, or about all of them.

import { AnimatePresence, motion } from "motion/react";
import { Fragment, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { api, asTrouble, meetings, type Answered, type Brief, type HistoryEntry, type Hit, type Meeting, type Trouble } from "../lib/api";
import { Cell } from "../lib/cell";
import { day, time } from "../lib/format";
import { isEnter } from "../lib/keys";
import { useBriefs, useNow } from "../lib/live";
import { quick } from "../lib/move";
import { useNav } from "../lib/nav";
import { keys } from "../lib/platform";
import { failed } from "../lib/say";
import { serviceOf } from "../lib/services";
import { useStore } from "../lib/store";
import { light } from "../lib/theme";
import { IDEAS, nameOf } from "../pages/meeting/Summary";
import { findSettings } from "../pages/Settings";
import { useWorld } from "../pages/settings/parts";
import { Answer, withoutMarks } from "./Answer";
import { Cover } from "./Cover";
import { marked, Marked, wordsOf } from "./Find";
import { Fix } from "./Fix";
import { Ask, Close, Down, File, Gear, Mic, Night, Return, Search as Glass, Sun, Waves } from "./icons";
import { Copied, Fits, useMoment } from "./parts";
import { useRecording } from "./Recorder";
import { titleOf } from "./Side";
import { Button, cx } from "./ui";

/** Whether it is open. */
export const finding = new Cell(false);
/** The meeting that is asked about, or all of them. */
const about = new Cell<Meeting | null>(null);
export function openSearch(m: Meeting | null = null) {
  if (asked.value && (asked.value.m?.id ?? null) !== (m?.id ?? null) && !asked.value.waits) asked.set(null);
  about.set(m);
  finding.set(true);
}

/** What was asked. It lives outside the window: whoever closes it doesn't lose the answer. */
interface Asked {
  q: string;
  m: Meeting | null;
  waits: boolean;
  /** Something else is being typed. It still counts as what was said before. */
  aside?: boolean;
  answer: Answered | null;
  trouble: Trouble | null;
  /** What was asked right before it, and answered. */
  before: [string, string][];
}
const asked = new Cell<Asked | null>(null);
function put(q: string, m: Meeting | null) {
  const last = asked.value;
  const before: [string, string][] = last?.answer && !m && !last.m ? [...last.before, [last.q, withoutMarks(last.answer.text)] as [string, string]].slice(-3) : [];
  const own: Asked = { q, m, waits: true, answer: null, trouble: null, before };
  asked.set(own);
  const done = (change: Partial<Asked>) => asked.value === own && asked.set({ ...own, waits: false, ...change });
  const answer = m
    ? meetings.ask(m.id, q).then((text): Answered => ({
        // The marks of one meeting are lines, those of several are sources.
        text: text.replace(/\[(\d+(?:[,–-]\s*\d+)*)\]/g, (_, all: string) => [...all.matchAll(/\d+/g)].map((n) => `[${n[0]}]`).join("")),
        sources: m.lines.map((l, line) => ({ id: m.id, line, at: l.start })),
      }))
    : meetings.askAll(q, before);
  answer.then(
    (answer) => done({ answer }),
    (e) => done({ trouble: asTrouble(e) }),
  );
}

/** What works for everybody. */
const TRY = ["What did I promise to do?", "What was decided in the last meetings?", "What is still open?"];
const ASKS = /^(who|whom|whose|what|when|where|why|how|which|did|does|do|is|are|was|were|can|could|will|would|should|has|have|summari[sz]e|write|list|tell|explain|compare)\s/i;
const begins = (text: string, words: string[]) => words.every((w) => text.toLowerCase().split(/[\s-]+/).some((x) => x.startsWith(w.toLowerCase())));
/** The part of a long text that shows what was found in it. */
function around(text: string, words: string[]): string {
  const parts = marked(text, words);
  const before = parts.findIndex((p) => p.is);
  const at = parts.slice(0, before).reduce((n, p) => n + p.text.length, 0);
  if (before < 1 || at < 44) return text;
  const from = text.indexOf(" ", at - 30);
  return `… ${text.slice(from > 0 && from < at ? from + 1 : at)}`;
}

interface Item {
  id: string;
  go: () => void;
  view: ReactNode;
  /** What stands above it, where something else begins. */
  head?: string;
}

function Box() {
  const m = about.use();
  const last = asked.use();
  // What was asked about something else waits until that is open again.
  const now = last && !last.aside && (last.m?.id ?? null) === (m?.id ?? null) ? last : null;
  const { go } = useNav();
  const { settings, update } = useStore();
  const { record, stop, open: openFile } = useRecording();
  const running = useNow((n) => !!n);
  const world = useWorld();
  const briefs = useBriefs();
  const list = useMemo(() => (briefs ?? []).filter((b) => b.state !== "recording"), [briefs]);
  const [q, setQ] = useState(now?.q ?? "");
  const [at, setAt] = useState(0);
  const [hits, setHits] = useState<{ q: string; list: Hit[] } | null>(null);
  /** How many more meetings than at first. */
  const [more, setMore] = useState(0);
  const [said, setSaid] = useState<HistoryEntry[]>([]);
  const input = useRef<HTMLInputElement>(null);
  const results = useRef<HTMLDivElement>(null);
  const query = q.trim();
  const can = !!settings.meetings.llm.provider;

  const close = () => finding.set(false);
  const ask = (text: string) => {
    if (!can) {
      close();
      return go({ page: "settings", tab: "models", find: "services" });
    }
    setQ(text);
    put(text, m);
  };
  const toMeeting = (id: string, line?: number | null) => {
    close();
    go(line === undefined || line === null ? { page: "meeting", id } : { page: "meeting", id, line });
  };

  useEffect(() => {
    api.history().then(setSaid, console.error);
    input.current?.select();
  }, []);
  useEffect(() => {
    if (!query || m) return setHits(null);
    let live = true;
    const show = (list: Hit[]) => live && setHits({ q: query, list });
    const wait = window.setTimeout(
      () =>
        meetings.search(query).then(show, (e) => {
          console.error(e);
          show([]);
        }),
      90,
    );
    return () => {
      live = false;
      window.clearTimeout(wait);
    };
  }, [query, m, briefs]);

  const words = wordsOf(query);
  // "Will Smith" is a name, and so is whatever a meeting is called.
  const called = (b: Brief) => words.every((w) => `${titleOf(b)} ${b.people.join(" ")}`.toLowerCase().includes(w.toLowerCase()));
  const asks = /\?$/.test(query) || (ASKS.test(query) && words.length > 2 && !list.some(called));
  // Hits of what was typed before are no answer to what is typed now.
  const fresh = !query || !!m || hits?.q === query;
  const deeds = useMemo(() => {
    const start = (name: string, words: string, icon: ReactNode, go: () => void, keys?: string) => ({ name, words, icon, go, keys });
    return [
      ...(running
        ? [start("Stop recording", "end meeting finish", <i className="dot" />, stop, keys("."))]
        : [start("Record a call", "record meeting start new call online", <i className="dot" />, () => record("computer"), keys("R")), start("Record a meeting in this room", "record meeting start new microphone people", <i className="dot" />, () => record("room"), keys("Shift+R"))]),
      start("Open a recording…", "open file import audio video", <File />, openFile, keys("O")),
      start("Dictation", "dictations dictated history", <Mic />, () => go({ page: "dictations" })),
      start("Settings", "preferences options", <Gear />, () => go({ page: "settings", tab: "general" }), keys(",")),
      start(light.value ? "Dark appearance" : "Light appearance", "dark light appearance theme night mode", light.value ? <Night /> : <Sun />, () => update((s) => void (s.general.theme = light.value ? "dark" : "light"))),
    ];
  }, [running, record, stop, openFile, go, update]);

  const items = useMemo<Item[]>(() => {
    const own = (text: string, sub?: string): Item => ({
      id: `ask:${text}`,
      go: () => ask(text),
      view: (
        <>
          <span className="glyph">
            <Ask />
          </span>
          <span className="two">
            <b>{nameOf(text)}</b>
            {sub && <small>{sub}</small>}
          </span>
        </>
      ),
    });
    const row = (b: Brief, sub: ReactNode, line?: number | null, when?: string): Item => ({
      id: b.id,
      go: () => toMeeting(b.id, line),
      view: (
        <>
          <Cover b={b} size={32} />
          <span className="two">
            <b>
              <Marked text={titleOf(b)} words={words} />
            </b>
            <small>{sub}</small>
          </span>
          {when && <span className="when">{when}</span>}
        </>
      ),
    });
    const needs = can ? undefined : "First choose a model that answers";
    if (m) return query ? [{ ...own(query, needs ?? "Answer from this meeting"), head: undefined }] : IDEAS.map((x, i) => ({ ...own(x.ask, i ? undefined : needs), head: i ? undefined : "Try asking" }));
    if (!query) {
      const tries = list.length > 1 && can ? TRY.map((t, i) => ({ ...own(t), head: i ? undefined : "Try asking" })) : [];
      return [...tries, ...list.slice(0, 4).map((b, i) => ({ ...row(b, `${day(b.started)}, ${time(b.started)}`), head: i ? undefined : "Recent" }))];
    }
    // What is called that, or whoever was there, comes before what only mentions it.
    const found = (hits?.list ?? [])
      .flatMap((h) => {
        const b = list.find((x) => x.id === h.id);
        return b ? [{ h, b, first: Number(called(b)) }] : [];
      })
      .sort((x, y) => y.first - x.first)
      .map(({ h, b }) => row(b, h.passage ? <Marked text={around(h.passage, words)} words={words} /> : time(b.started), h.line, day(b.started)));
    const all = words.map((w) => w.toLowerCase());
    // The page of the dictations shows the rest of them.
    const dictated = said
      .filter((d) => all.every((w) => `${d.text}\n${d.transcript}`.toLowerCase().includes(w)))
      .slice(0, 2)
      .map((d): Item => ({
        id: `d${d.id}`,
        go: () => {
          close();
          go({ page: "dictations", find: query });
        },
        view: (
          <>
            <span className="glyph">
              <Waves />
            </span>
            <span className="two">
              <b>
                <Marked text={around(d.text, words)} words={words} />
              </b>
              <small>{d.app ? `Dictated in ${d.app}` : "Dictated"}</small>
            </span>
            <span className="when">{day(d.ts)}</span>
          </>
        ),
      }));
    const does = asks
      ? []
      : deeds
          .filter((d) => begins(`${d.words} ${d.name}`, words))
          .map((d): Item => ({
            id: d.name,
            go: () => {
              close();
              d.go();
            },
            view: (
              <>
                <span className="glyph">{d.icon}</span>
                <span className="two">
                  <b>{d.name}</b>
                </span>
                {d.keys && <span className="when">{d.keys}</span>}
              </>
            ),
          }));
    const sets = asks
      ? []
      : findSettings(query, world)
          .slice(0, 3)
          .map((s): Item => ({
            id: `s${s.tab}${s.id}`,
            go: () => {
              close();
              go({ page: "settings", tab: s.tab, find: s.id });
            },
            view: (
              <>
                <span className="glyph">
                  <Gear />
                </span>
                <span className="two">
                  <b>{s.title}</b>
                  <small>Settings · {s.page}</small>
                </span>
              </>
            ),
          }));
    const answers = list.length ? [own(query, needs ?? "Answer from your meetings")] : [];
    const first = (asks ? 3 : does.length + sets.length ? 5 : 8) + more;
    // For a single one more there is a place, too.
    const left = found.length - first > 1 ? found.length - first : 0;
    const few = left ? found.slice(0, first) : found;
    if (left)
      few.push({
        id: `more${first}`,
        go: () => setMore((n) => n + 30),
        view: (
          <>
            <span className="glyph">
              <Down />
            </span>
            <span className="two">
              <b>Show {left} more meetings</b>
            </span>
          </>
        ),
      });
    if (asks) return [...answers, ...few, ...dictated];
    // Somebody who types "rec" wants to record. A name that is only in a meeting comes first otherwise.
    const rest = does.length && few.length + dictated.length < 3 ? [...does, ...few, ...dictated, ...sets] : [...few, ...dictated, ...does, ...sets];
    return words.length > 1 || !rest.length ? [...rest, ...answers] : rest;
  }, [query, list, hits, said, deeds, m, can, world, asks, more]);
  useEffect(() => {
    setAt(0);
    setMore(0);
  }, [query, m]);
  useEffect(() => void results.current?.querySelector(".hit.on")?.scrollIntoView({ block: "nearest" }), [at]);
  const chosen = Math.min(at, items.length - 1);

  // The meetings the answer comes from, each with the first place it names there.
  const sources = useMemo(() => {
    if (!now?.answer || now.m) return [];
    const out = new Map<string, number | null>();
    for (const [, n] of now.answer.text.matchAll(/\[(\d+)\]/g)) {
      const s = now.answer.sources[Number(n) - 1];
      if (s && (out.get(s.id) ?? null) === null) out.set(s.id, s.line);
    }
    return [...out].flatMap(([id, line]) => {
      const b = list.find((x) => x.id === id);
      return b ? [{ b, line }] : [];
    });
  }, [now, list]);
  const looks = !fresh && !items.length;

  // Enter was quicker than the search. It opens the first thing that is found.
  const eager = useRef(false);
  useEffect(() => {
    if (!eager.current || !fresh) return;
    eager.current = false;
    items[0]?.go();
  }, [fresh, items]);

  // The keys work wherever in the box the user has clicked, and nowhere behind it.
  const box = useRef<HTMLDivElement>(null);
  const keyed = useRef<(e: KeyboardEvent) => void>(() => {});
  keyed.current = (e) => {
    const typing = e.target === input.current;
    if (e.isComposing) return;
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      if (!now) return close();
      asked.set(null);
      return input.current?.focus();
    }
    if (e.key === "Tab") {
      e.preventDefault();
      const all = [...box.current!.querySelectorAll<HTMLElement>('input, button:not([tabindex="-1"])')];
      const to = all.indexOf(document.activeElement as HTMLElement) + (e.shiftKey ? -1 : 1);
      return all[(to + all.length) % all.length].focus();
    }
    if (isEnter(e)) {
      // A button does it by itself.
      if ((e.target as HTMLElement).closest("button")) return;
      e.preventDefault();
      if (now?.trouble) return put(now.q, now.m);
      if (now) return void (sources[0] && toMeeting(sources[0].b.id, sources[0].line));
      if (fresh || asks) items[chosen]?.go();
      else eager.current = true;
      return;
    }
    // Once more, so that nobody loses it who only wants to empty the field.
    if (typing && e.key === "Backspace" && !e.repeat && !q && m) return about.set(null);
    const by = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (by && !now && items.length) {
      e.preventDefault();
      return setAt((chosen + by + items.length) % items.length);
    }
    // Whoever goes on typing goes on in the field.
    if (!typing && e.key.length === 1 && e.key !== " " && !e.metaKey && !e.ctrlKey && !e.altKey) input.current?.focus();
  };
  useEffect(() => {
    const key = (e: KeyboardEvent) => keyed.current(e);
    window.addEventListener("keydown", key, true);
    return () => window.removeEventListener("keydown", key, true);
  }, []);
  return (
    <motion.div ref={box} className="box" role="dialog" aria-modal="true" aria-label="Search" initial={{ opacity: 0, scale: 0.965, y: -8 }} animate={{ opacity: 1, scale: 1, y: 0 }} exit={{ opacity: 0, scale: 0.98, transition: { duration: 0.1 } }} transition={{ ...quick, opacity: { duration: 0.12 } }}>
      <div className="ask">
        {m ? (
          <span className="scope">
            <Cover b={{ ...m, people: m.speakers.map((s) => s.label), voices: list.find((b) => b.id === m.id)?.voices ?? "", overview: "", open: 0, trouble: false }} size={22} />
            <span>{titleOf(m)}</span>
            <button
              type="button"
              aria-label="Search everything instead"
              onClick={() => {
                about.set(null);
                asked.set(null);
                input.current?.focus();
              }}
            >
              <Close size={12} />
            </button>
          </span>
        ) : (
          <Glass size={18} />
        )}
        <input
          ref={input}
          value={q}
          autoFocus
          placeholder={m ? "Ask about this meeting" : "Search or ask a question"}
          aria-label={m ? "Ask about this meeting" : "Search or ask a question"}
          autoComplete="off"
          spellCheck={false}
          onChange={(e) => {
            eager.current = false;
            setQ(e.target.value);
            if (now) asked.set(now.waits ? null : { ...now, aside: true });
          }}
        />
        <kbd>esc</kbd>
      </div>
      <div className="results" ref={results}>
        <Fits>
          {now ? (
            <Replied now={now} sources={sources} toMeeting={toMeeting} close={close} />
          ) : items.length ? (
            items.map((x, i) => (
              <Fragment key={x.id}>
                {x.head && <h3>{x.head}</h3>}
                <button type="button" tabIndex={-1} className={cx("hit", i === chosen && "on")} onPointerMove={() => setAt(i)} onClick={x.go}>
                  {i === chosen && <motion.span layoutId="hit" className="glide" transition={quick} />}
                  {x.view}
                  <motion.kbd initial={false} animate={{ opacity: i === chosen ? 1 : 0 }} transition={{ duration: 0.12 }}>
                    <Return size={14} />
                  </motion.kbd>
                </button>
              </Fragment>
            ))
          ) : (
            <p className="none">{!query ? "Search your meetings, dictations and settings." : looks ? " " : `Nothing was found for “${query}”.`}</p>
          )}
        </Fits>
      </div>
    </motion.div>
  );
}

function Replied({ now, sources, toMeeting, close }: { now: Asked; sources: { b: Brief; line: number | null }[]; toMeeting: (id: string, line?: number | null) => void; close: () => void }) {
  const [is, set] = useMoment();
  const { llm } = useStore().settings.meetings;
  const writer = llm.provider === "custom" ? "your own server" : (serviceOf(llm.provider)?.name ?? "a model");
  const a = now.answer;
  if (now.waits)
    return (
      <p className="thinks" role="status" aria-label="Looking for the answer">
        <i />
        <i />
        <i />
      </p>
    );
  if (now.trouble)
    return (
      <div className="answer">
        <p>
          <b>That didn’t work.</b> {now.trouble.text}
        </p>
        <span className="after fixes">
          <span onClick={close}>
            <Fix trouble={now.trouble} />
          </span>
          <Button onClick={() => put(now.q, now.m)}>Try again</Button>
        </span>
      </div>
    );
  return (
    <motion.div className="answer" initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0 }} transition={{ type: "spring", stiffness: 300, damping: 32 }}>
      <div className="selectable says-so">
        <Answer
          big
          text={a!.text}
          refOf={(n) => {
            const s = a!.sources[n - 1];
            const b = sources.find((x) => x.b.id === s?.id)?.b ?? now.m;
            return s && s.line !== null && b ? { at: s.at, title: now.m ? "Show in the transcript" : `${titleOf(b)}, ${day(b.started)}`, go: () => toMeeting(s.id, s.line) } : null;
          }}
        />
      </div>
      {sources.slice(0, 4).map(({ b, line }) => (
        <button key={b.id} type="button" className="hit" onClick={() => toMeeting(b.id, line)}>
          <Cover b={b} size={32} />
          <span className="two">
            <b>{titleOf(b)}</b>
            <small>
              {day(b.started)}, {time(b.started)}
            </small>
          </span>
        </button>
      ))}
      <span className="after">
        <button type="button" className="text-button" onClick={() => api.copy(withoutMarks(a!.text)).then(set, failed)}>
          <Copied is={is} /> {is ? "Copied" : "Copy"}
        </button>
        <small>{now.m ? "Kept with the meeting, below its summary." : `Written by ${writer} from parts of your meetings. Check what matters.`}</small>
      </span>
    </motion.div>
  );
}

export function Search() {
  const open = finding.use();
  return (
    <AnimatePresence>
      {open && (
        <motion.div className="over">
          <motion.i className="veil" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0, transition: { duration: 0.14 } }} transition={{ duration: 0.2 }} onPointerDown={() => finding.set(false)} />
          <Box />
        </motion.div>
      )}
    </AnimatePresence>
  );
}
