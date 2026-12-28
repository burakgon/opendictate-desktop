// One place to find everything. A question that is typed here is asked on the page of the meetings (AskField.tsx).

import { AnimatePresence, motion } from "motion/react";
import { Fragment, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { api, meetings, type Brief, type HistoryEntry, type Hit } from "../lib/api";
import { Cell } from "../lib/cell";
import { day, time } from "../lib/format";
import { isEnter } from "../lib/keys";
import { useBriefs, useNow } from "../lib/live";
import { pops, quick } from "../lib/move";
import { useNav } from "../lib/nav";
import { keys } from "../lib/platform";
import { useStore } from "../lib/store";
import { light } from "../lib/theme";
import { calm } from "../lib/tick";
import { findSettings } from "../pages/Settings";
import { useWorld } from "../pages/settings/parts";
import { askThem } from "./AskField";
import { Cover } from "./Cover";
import { marked, Marked, wordsOf } from "./Find";
import { AppIcon, useApp } from "./AppIcon";
import { Ask, BookSolid, Down, File, GearSolid, HomeSolid, MicSolid, Night, PeopleSolid, Return, Search as Glass, StarSolid, Sun } from "./icons";
import { Fits } from "./parts";
import { useRecording } from "./Recorder";
import { titleOf } from "./Side";
import { cx } from "./ui";

/** Whether it is open. */
export const finding = new Cell(false);
/** The button it was opened with, if it was one. It comes out of it. */
let button: { at: DOMRect; when: number } | null = null;
export const fromHere = (el: HTMLElement) => void (button = { at: el.getBoundingClientRect(), when: performance.now() });
export const openSearch = () => finding.set(true);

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

/** What stands before something that was found. All of them take the same room. */
const Pic = ({ children }: { children: ReactNode }) => <span className="pic">{children}</span>;

interface Item {
  id: string;
  go: () => void;
  view: ReactNode;
  /** What stands above it, where something else begins. */
  head?: string;
}

function Box() {
  const { go } = useNav();
  const { settings, update } = useStore();
  const { record, stop, open: openFile } = useRecording();
  const running = useNow((n) => !!n);
  const world = useWorld();
  const briefs = useBriefs();
  const list = useMemo(() => (briefs ?? []).filter((b) => b.state !== "recording"), [briefs]);
  const [q, setQ] = useState("");
  const [at, setAt] = useState(0);
  const [hits, setHits] = useState<{ q: string; list: Hit[] } | null>(null);
  /** How many more meetings than at first. */
  const [more, setMore] = useState(0);
  const [said, setSaid] = useState<HistoryEntry[]>([]);
  const input = useRef<HTMLInputElement>(null);
  const results = useRef<HTMLDivElement>(null);
  const query = q.trim();
  const close = () => finding.set(false);
  const ask = (text: string) => {
    close();
    go({ page: "meetings" });
    if (settings.meetings.llm.provider) askThem(text);
    else go({ page: "meetings", how: { step: "sums" } });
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
    if (!query) return setHits(null);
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
  }, [query, briefs]);

  const words = wordsOf(query);
  // "Will Smith" is a name, and so is whatever a meeting is called.
  const called = (b: Brief) => words.every((w) => `${titleOf(b)} ${b.people.join(" ")}`.toLowerCase().includes(w.toLowerCase()));
  const asks = /\?$/.test(query) || (ASKS.test(query) && words.length > 2 && !list.some(called));
  // Hits of what was typed before are no answer to what is typed now.
  const fresh = !query || hits?.q === query;
  const deeds = useMemo(() => {
    const start = (name: string, words: string, tint: string, icon: ReactNode, go: () => void, keys?: string) => ({ name, words, tint, icon, go, keys });
    return [
      ...(running
        ? [start("Stop recording", "end meeting finish", "coral", <i className="dot" />, stop, keys("."))]
        : [start("Record a meeting", "record call start new online room people", "coral", <i className="dot" />, record, keys("R"))]),
      start("Import a recording…", "open file import audio video", "graphite", <File />, openFile, keys("O")),
      start("What I said", "dictation dictations dictated history home", "night", <MicSolid />, () => go({ page: "home" })),
      start("Commands", "commands change text actions", "blue", <StarSolid />, () => go({ page: "commands" })),
      start("Words", "words names terms vocabulary dictionary spelling replacements snippets", "gold", <BookSolid />, () => go({ page: "words" })),
      start("Settings", "preferences options", "graphite", <GearSolid />, () => go({ page: "settings", tab: "general" }), keys(",")),
      start(light.value ? "Dark appearance" : "Light appearance", "dark light appearance theme night mode", "night", light.value ? <Night /> : <Sun />, () => update((s) => void (s.general.theme = light.value ? "dark" : "light"))),
    ];
  }, [running, record, stop, openFile, go, update]);

  const items = useMemo<Item[]>(() => {
    const own = (text: string, sub?: string): Item => ({
      id: `ask:${text}`,
      go: () => ask(text),
      view: (
        <>
          <Pic>
            <span className="tint violet">
              <Ask />
            </span>
          </Pic>
          <span className="two">
            <b>{text}</b>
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
          <Pic>
            <Cover b={b} size={32} />
          </Pic>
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
    if (!query) {
      return list.slice(0, 4).map((b, i) => ({ ...row(b, `${day(b.started)}, ${time(b.started)}`), head: i ? undefined : "Recent meetings" }));
    }
    // What is called that, or whoever was there, comes before what only mentions it.
    const found = (hits?.list ?? [])
      .flatMap((h) => {
        const b = list.find((x) => x.id === h.id);
        return b ? [{ h, b, first: Number(called(b)) }] : [];
      })
      .sort((x, y) => y.first - x.first)
      .map(({ h, b }) =>
        row(
          b,
          h.passage ? (
            <>
              {h.who && <i>{h.who === "Me" ? "You" : h.who}: </i>}
              <Marked text={around(h.passage, words)} words={words} />
            </>
          ) : (
            time(b.started)
          ),
          h.line,
          day(b.started),
        ),
      );
    const all = words.map((w) => w.toLowerCase());
    // The page of the dictations shows the rest of them.
    const dictated = said
      .filter((d) => all.every((w) => `${d.text}\n${d.transcript}`.toLowerCase().includes(w)))
      .slice(0, 2)
      .map((d): Item => ({
        id: `d${d.id}`,
        go: () => {
          close();
          go({ page: "home", find: query });
        },
        view: (
          <>
            <Pic>
              <AppIcon id={d.app} size={28} />
            </Pic>
            <span className="two">
              <b>
                <Marked text={around(d.text, words)} words={words} />
              </b>
              <In app={d.app} />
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
                <Pic>
                  <span className={cx("tint", d.tint)}>{d.icon}</span>
                </Pic>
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
            id: `s${s.where}${s.id}`,
            go: () => {
              close();
              go(s.to);
            },
            view: (
              <>
                <Pic>
                  <span className={cx("tint", s.to.page === "home" ? "night" : s.to.page === "meetings" ? "pink" : s.to.page === "commands" ? "blue" : "graphite")}>{s.to.page === "home" ? <HomeSolid /> : s.to.page === "meetings" ? <PeopleSolid /> : s.to.page === "commands" ? <StarSolid /> : <GearSolid />}</span>
                </Pic>
                <span className="two">
                  <b>{s.title}</b>
                  <small>{s.where}</small>
                </span>
              </>
            ),
          }));
    const answers = list.length ? [own(query, "Ask your meetings")] : [];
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
            <Pic>
              <span className="glyph">
                <Down />
              </span>
            </Pic>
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
  }, [query, list, hits, said, deeds, world, asks, more]);
  useEffect(() => {
    setAt(0);
    setMore(0);
  }, [query]);
  useEffect(() => void results.current?.querySelector(".hit.on")?.scrollIntoView({ block: "nearest" }), [at]);
  const chosen = Math.min(at, items.length - 1);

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
      return close();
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
      if (fresh || asks) items[chosen]?.go();
      else eager.current = true;
      return;
    }
    const by = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (by && items.length) {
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
  const [from] = useState(() => {
    const win = document.querySelector(".win")?.getBoundingClientRect();
    if (!win || !button || performance.now() - button.when > 500 || calm()) return null;
    // Where it will be is said in the styles (`.over`, `.box`).
    const wide = Math.min(620, win.width - 48);
    return { x: button.at.left - win.left - (win.width - wide) / 2, y: button.at.top - win.top - 84, scale: button.at.width / wide };
  });
  return (
    <motion.div ref={box} className="box" role="dialog" aria-modal="true" aria-label="Search" style={from ? { originX: 0, originY: 0 } : undefined} initial={from ? { opacity: 0, ...from } : { opacity: 0, scale: 0.86 }} animate={{ opacity: 1, scale: 1, x: 0, y: 0 }} exit={{ opacity: 0, scale: 0.96, transition: { duration: 0.1 } }} transition={{ ...pops, damping: 37, opacity: { duration: 0.07 } }}>
      <div className="ask">
        <Glass size={18} />
        <input
          ref={input}
          value={q}
          autoFocus
          placeholder="Search meetings, dictations and settings"
          aria-label="Search"
          autoComplete="off"
          spellCheck={false}
          onChange={(e) => {
            eager.current = false;
            setQ(e.target.value);
          }}
        />
        <kbd>esc</kbd>
      </div>
      <div className="results" ref={results}>
        <Fits>
          {items.length ? (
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

function In({ app }: { app: string | null }) {
  const about = useApp(app);
  return <small>{about ? `Dictated in ${about.name}` : "Dictated"}</small>;
}
