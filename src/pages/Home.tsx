// Where the window opens: what it does, in three sentences, and everything that was said. Whoever is new is shown how it
// works, and can try it.

import { AnimatePresence, motion } from "motion/react";
import { startTransition, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Find, FIND, wordsOf } from "../components/Find";
import { Down, Tick } from "../components/icons";
import { Switcher } from "../components/Switcher";
import { Issues } from "../components/Issues";
import { Met } from "../components/Met";
import { Page } from "../components/Page";
import { Swap, Tells, useLess } from "../components/parts";
import { RecordIt } from "../components/RecordIt";
import { Copy, Trash } from "../components/icons";
import { remove as removeMeetings } from "../components/Deleted";
import { endPicking, PickBar, Select, usePickable, usePicking } from "../components/Picking";
import { Button } from "../components/ui";
import { Rows } from "../components/Rows";
import { Said } from "../components/Said";
import { over, titleOf } from "../components/Side";
import { cx, Link, Popover } from "../components/ui";
import { api, useEvent, type Brief, type HistoryEntry, type Stats } from "../lib/api";
import { count, day, length } from "../lib/format";
import { useBriefs, useNow } from "../lib/live";
import { hazy, quick, rise } from "../lib/move";
import { computer } from "../lib/platform";
import { failed, say } from "../lib/say";
import { useNav } from "../lib/nav";
import { useStore } from "../lib/store";
import { Stage, type Way } from "./home/Stage";
import { Three } from "./home/Three";

/** Whoever has done it that often doesn't need to be shown. */
const KNOWS = 5;
/** How many are drawn at first, and how many more when their end comes near. */
const FIRST = 30;
const MORE = 60;
/** As it was when the page was left. */
let drawn = FIRST;

type Item = { at: number; key: string; e?: HistoryEntry; b?: Brief };
type Only = "all" | "dictated" | "changed" | "meetings";
const ONLY: [Only, string][] = [
  ["all", "Everything"],
  ["dictated", "Dictation"],
  ["changed", "Commands"],
  ["meetings", "Meetings"],
];
let chosen: Only = "all";
const NONE: Record<Only, string> = { all: "", dictated: "Nothing was dictated yet.", changed: "No commands yet. Select some text, hold the key and say how to change it.", meetings: "No meeting was recorded yet." };

export const unfolds = { initial: { height: 0, opacity: 0 }, animate: { height: "auto", opacity: 1 }, exit: { height: 0, opacity: 0 }, transition: { type: "spring", stiffness: 340, damping: 38, opacity: { duration: 0.2 } } } as const;

/** What of all this is shown. In a small window there is only room for the one that is chosen. */
function Which({ only, set }: { only: Only; set: (o: Only) => void }) {
  const box = useRef<HTMLSpanElement>(null);
  const few = useLess(box, 620);
  return (
    <span ref={box} className="which-of">
      {few ? <Pulls only={only} set={set} /> : <Switcher label="What is shown" even={false} value={only} set={set} options={ONLY.map(([value, name]) => ({ value, name }))} />}
    </span>
  );
}
function Pulls({ only, set }: { only: Only; set: (o: Only) => void }) {
  return (
    <Popover
      align="end"
      button={(p) => (
        <button type="button" className={cx("pull", p["aria-expanded"] && "on")} {...p}>
          <Swap text={ONLY.find(([id]) => id === only)![1]} />
          <Down size={14} />
        </button>
      )}
    >
      {(close) =>
        ONLY.map(([id, name]) => (
          <button key={id} type="button" role="menuitemradio" aria-checked={id === only} onClick={() => (close(), set(id))}>
            <span>{name}</span>
            {id === only && <Tick size={14} />}
          </button>
        ))
      }
    </Popover>
  );
}

/** Draws more of them before somebody gets to the end. */
function End({ onNear }: { onNear: () => void }) {
  const mark = useRef<HTMLElement>(null);
  const near = useRef(onNear);
  near.current = onNear;
  useEffect(() => {
    const seen = new IntersectionObserver((all) => all.some((x) => x.isIntersecting) && near.current(), { root: mark.current!.closest(".scroll"), rootMargin: "0px 0px 1400px" });
    seen.observe(mark.current!);
    return () => seen.disconnect();
  });
  return <i ref={mark} className="goes-on" />;
}

export function Home() {
  const { settings, update } = useStore();
  const { route } = useNav();
  const briefs = useBriefs();
  const [entries, setEntries] = useState<HistoryEntry[] | null>(null);
  const [stats, setStats] = useState<Stats | null>(null);
  /** It is new here. That doesn't change under the eyes of who is just trying it. */
  const [learns, setLearns] = useState(false);
  const [open, setOpen] = useState<Way | null>(null);
  const [tried, setTried] = useState<Set<Way>>(new Set());
  const [own, setOwn] = useState("");
  const [only, setOnly] = useState<Only>(chosen);
  const [many, setMany] = useState(drawn);
  /** What is looked for on this page. */
  const [query, setQuery] = useState<string | null>(null);
  useEffect(() => {
    if (route.page === "home" && route.find) setQuery(route.find);
  }, [route]);
  useEffect(() => {
    const find = (e: Event) => {
      e.preventDefault();
      setQuery((q) => q ?? "");
    };
    window.addEventListener(FIND, find);
    return () => window.removeEventListener(FIND, find);
  }, []);
  const words = useMemo(() => wordsOf(query ?? ""), [query]);
  const fresh = useRef(new Set<number>());
  const load = () => void api.history().then(setEntries, console.error);
  const sum = () => void api.stats().then(setStats, console.error);
  useEffect(() => (load(), sum()), []);
  useEffect(() => void ([chosen, drawn] = [only, many]), [only, many]);
  // It begins with the first of the three that wasn't done yet.
  const began = useRef(false);
  useLayoutEffect(() => {
    if (began.current || !stats || !briefs) return;
    began.current = true;
    if (stats.dictations + stats.commands >= KNOWS) return;
    setLearns(true);
    setOpen(!stats.dictations ? "dictate" : !stats.commands ? "change" : briefs.length ? null : "meeting");
  }, [stats, briefs]);
  useEvent<HistoryEntry | null>("od://history", (e) => {
    sum();
    // Another version of it, or several that are gone.
    if (!e || !settings.general.history_enabled) return load();
    fresh.current.add(e.id);
    setEntries((l) => [e, ...(l ?? []).filter((x) => x.id !== e.id)]);
  });
  const remove = useCallback((id: number) => {
    setEntries((l) => l && l.filter((x) => x.id !== id));
    api.deleteHistory(id).then(() => say("Deleted", false, { name: "Undo", does: () => void api.restoreHistory(id).then(load, failed) }), failed);
  }, []);
  const change = useCallback((e: HistoryEntry) => setEntries((l) => l && l.map((x) => (x.id === e.id ? e : x))), []);
  const tries = useCallback((way: Way, text: string) => {
    setTried((t) => new Set(t).add(way));
    if (way === "dictate") setOwn(text);
  }, []);
  const beside = useRef<HTMLDivElement>(null);
  /** Another list begins with what is newest in it, and not in the middle. */
  const show = (next: Only) => {
    setMany(FIRST);
    setOnly(next);
    const view = beside.current?.closest(".scroll");
    const list = beside.current?.nextElementSibling;
    if (view && list) view.scrollTop = Math.min(view.scrollTop, Math.max(0, (list as HTMLElement).offsetTop - 14));
  };
  const empty = async () => {
    if (!(await api.confirm("Delete everything you dictated?", "The list is emptied. Meetings stay.", "Delete All"))) return;
    try {
      await api.clearHistory();
      load();
      say("Deleted");
    } catch (e) {
      failed(e);
    }
  };

  const items = useMemo(() => {
    const has = (text: string) => words.every((w) => text.toLowerCase().includes(w.toLowerCase()));
    const said = (entries ?? []).filter((e) => has(`${e.text}\n${e.transcript}`) && (only === "all" || (only === "dictated" ? e.kind === "dictation" : only === "changed" && e.kind !== "dictation")));
    const all: Item[] = [...said.map((e) => ({ at: e.ts, key: `e${e.id}`, e })), ...(only === "all" || only === "meetings" ? (briefs ?? []) : []).filter(over).filter((b) => !words.length || has(`${titleOf(b)} ${b.people.join(" ")} ${b.overview}`)).map((b) => ({ at: b.started, key: b.id, b }))];
    return all.sort((a, b) => b.at - a.at);
  }, [entries, briefs, only, words]);
  const days = useMemo(() => {
    const all: { day: string; list: Item[] }[] = [];
    for (const x of items.slice(0, many)) {
      const on = day(x.at);
      if (all[all.length - 1]?.day !== on) all.push({ day: on, list: [] });
      all[all.length - 1].list.push(x);
    }
    return all;
  }, [items, many]);
  const picking = usePicking();
  usePickable(useMemo(() => items.map((x) => x.key), [items]));
  /** Everything that was picked, together. */
  const copyAll = (keys: string[]) => {
    const all = items.filter((x) => keys.includes(x.key)).reverse();
    api.copy(all.map((x) => (x.e ? x.e.text : `${titleOf(x.b!)}\n${x.b!.overview}`)).join("\n\n")).then(() => (endPicking(), say(count(all.length, "text") + " copied")), failed);
  };
  const deleteAll = async (keys: string[]) => {
    const said = keys.filter((k) => /^e-?\d+$/.test(k)).map((k) => Number(k.slice(1)));
    const met = keys.filter((k) => !/^e-?\d+$/.test(k));
    if ((said.length > 1 || (said.length && met.length)) && !(await api.confirm(`Delete ${count(said.length, "dictation")}?`, met.length ? `${said.length === 1 ? "It is" : "They are"} gone for good. The ${count(met.length, "meeting")} can be restored for 30 days.` : "They are gone for good.", "Delete"))) return;
    endPicking();
    if (said.length === 1 && !met.length) return remove(said[0]);
    setEntries((l) => l && l.filter((x) => !said.includes(x.id)));
    if (said.length) await api.clearHistory(said).catch(failed);
    if (met.length) await removeMeetings(met);
    else say(`${said.length} deleted`);
  };
  const running = useNow((n) => !!n);
  if (!entries || !briefs || !stats) return null;
  const some = entries.length > 0 || briefs.length > 0;
  const today = entries.reduce((n, e) => n + (e.kind === "dictation" && day(e.ts) === "Today" ? e.words : 0), 0);
  // Typing takes about 40 words a minute.
  const saved = (stats.words / 40) * 60 - stats.audio_secs;
  const sofar = `${count(stats.words, "word")} so far${saved > 600 ? `, ${length(saved)} faster than typing` : ""}`;
  const next: Partial<Record<Way, Way>> = { dictate: "change", change: "meeting" };
  return (
    <Page
      name="home"
      title="Home"
      by="home"
      gone={320}
      tools={(past) => (
        <AnimatePresence initial={false}>
          {past && !running && (
            <motion.span key="record" initial={{ opacity: 0, scale: 0.7, ...hazy(6) }} animate={{ opacity: 1, scale: 1, ...hazy(0) }} exit={{ opacity: 0, scale: 0.8, ...hazy(6), transition: { duration: 0.14 } }} transition={quick}>
              <RecordIt small />
            </motion.span>
          )}
        </AnimatePresence>
      )}
    >
      <article data-picking={picking || undefined} className={cx("page home", running && "records-now")}>
        <motion.div {...rise(0)}>
          <Three open={open} onOpen={setOpen} teaches={learns} />
        </motion.div>
        <Issues page="dictations" />
        <AnimatePresence initial={false}>
          {open && (
            <motion.div key="stage" className="unfolds" {...unfolds}>
              <Stage way={open} own={own} onTried={tries} onNext={next[open] && !tried.has(next[open]!) ? () => setOpen(next[open]!) : null} onClose={() => setOpen(null)} />
            </motion.div>
          )}
        </AnimatePresence>
        {some && (
          <div className={cx("beside", query !== null && "finds-it")} ref={beside}>
            {query !== null ? (
              <Find value={query} onChange={setQuery} placeholder="Find what was said" at={words.length ? count(items.length, "result") : null} onClose={() => setQuery(null)} />
            ) : (
              <Which only={only} set={show} />
            )}
          </div>
        )}
        <AnimatePresence mode="popLayout" initial={false}>
          <motion.div key={only} initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, transition: { duration: 0.06 } }} transition={{ ...quick, opacity: { duration: 0.16 } }}>
            <Rows>
              {days.map((d, i) => (
                <section key={d.day} className="day">
                  <h2>
                    {d.day}
                    {i === 0 && stats.words > 0 && (
                      <Tells text={`${sofar}.`} at="above">
                        <small>{d.day === "Today" && today > 0 ? count(today, "word") : `${count(stats.words, "word")} so far`}</small>
                      </Tells>
                    )}
                    {i === 0 && <Select />}
                  </h2>
                  <ul>
                    {d.list.map((x) => (x.e ? <Said key={x.key} e={x.e} words={words} fresh={fresh.current.has(x.e.id)} onChange={change} onDelete={remove} /> : <Met key={x.key} b={x.b!} />))}
                  </ul>
                </section>
              ))}
            </Rows>
            {items.length > many && <End key={many} onNear={() => startTransition(() => setMany((n) => n + MORE))} />}
            {some && !items.length && <p className="hint nothing">{words.length ? "Nothing was found." : NONE[only]}</p>}
          </motion.div>
        </AnimatePresence>
        {!entries.length && only !== "meetings" && (
          <p className="hint nothing">
            {settings.general.history_enabled ? (
              `What you say is listed here, and a click copies it again. The list never leaves this ${computer}.`
            ) : (
              <>
                What you say isn’t kept. <Link onClick={() => update((s) => void (s.general.history_enabled = true))}>Keep a list</Link>
              </>
            )}
          </p>
        )}
        {entries.length > 0 && items.length <= many && (only === "all" || only === "dictated") && (
          <p className="ends-with">
            <span>{sofar}.</span>
            <button type="button" className="text-button" onClick={empty}>
              Delete everything I dictated…
            </button>
          </p>
        )}
      </article>
      <PickBar all={items.length}>
        {(keys) => (
          <>
            <Button onClick={() => copyAll(keys)}>
              <Copy /> Copy
            </Button>
            <Button className="deletes" onClick={() => deleteAll(keys)}>
              <Trash /> Delete
            </Button>
          </>
        )}
      </PickBar>
    </Page>
  );
}
