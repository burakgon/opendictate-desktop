// The settings: a small window above the page, so that nobody loses the one they were on.

import { AnimatePresence, motion, useDragControls } from "motion/react";
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { Fold } from "../components/controls";
import { ChipSolid, Close, GearSolid, KeysSolid } from "../components/icons";
import { full, Moon } from "../components/Moon";
import { Switcher } from "../components/Switcher";
import { cx, IconButton, Notice } from "../components/ui";
import { TABS, useNav, type Route, type Sets, type Tab } from "../lib/nav";
import { useStore } from "../lib/store";
import { WAYS } from "./how/ways";
import { About } from "./settings/About";
import { Accounts } from "./settings/Accounts";
import { General } from "./settings/General";
import { Keys } from "./settings/Keys";
import type { Job } from "../lib/catalog";
import { Line, of, plain, shown, useWorld, type CardOf, type PageOf, type Row, type World } from "./settings/parts";

const PAGES: Record<Tab, PageOf> = { general: General, keys: Keys, accounts: Accounts, about: About };
const SIGNS: Record<Tab, ReactNode> = {
  general: (
    <span className="tint graphite">
      <GearSolid size={19} />
    </span>
  ),
  keys: (
    <span className="tint night">
      <KeysSolid size={19} />
    </span>
  ),
  accounts: (
    <span className="tint violet">
      <ChipSolid size={19} />
    </span>
  ),
  about: <Moon own size={30} rows={9} goal={full()} of="full" step={0} />,
};

/** The pages on which what is rarely needed is unfolded. */
const unfolded = new Set<Tab>();

export function SettingsWindow() {
  const { sets } = useNav();
  const { settings } = useStore();
  return <AnimatePresence>{sets && settings.onboarded && <Frame key="sets" sets={sets} />}</AnimatePresence>;
}

function Frame({ sets }: { sets: Sets }) {
  const { go, closeSets } = useNav();
  const drags = useDragControls();
  const box = useRef<HTMLDivElement>(null);
  /** It can be moved to see what is behind it, but not out of the window. */
  const within = useRef<HTMLDivElement>(null);
  const roll = useRef<HTMLDivElement>(null);
  const { tab } = sets;
  const at = TABS.findIndex((t) => t.id === tab);
  // From which side the page comes: from where its sign is.
  const before = useRef(at);
  const by = Math.sign(at - before.current);
  useEffect(() => void (before.current = at), [at]);
  useLayoutEffect(() => void roll.current?.scrollTo(0, 0), [tab]);

  // The one that is open has the focus, and gives it back.
  useEffect(() => {
    const was = document.activeElement as HTMLElement | null;
    box.current?.focus({ preventScroll: true });
    return () => was?.focus?.({ preventScroll: true });
  }, []);
  return (
    <div className="sets-over" ref={within}>
      <motion.div
        ref={box}
        className="sets-win"
        role="dialog"
        aria-label="Settings"
        tabIndex={-1}
        drag
        dragConstraints={within}
        dragListener={false}
        dragControls={drags}
        dragMomentum={false}
        dragElastic={0}
        initial={{ opacity: 0, scale: 0.94, y: 14 }}
        animate={{ opacity: 1, scale: 1, y: 0 }}
        exit={{ opacity: 0, scale: 0.97, transition: { duration: 0.13 } }}
        transition={{ type: "spring", stiffness: 420, damping: 34, opacity: { duration: 0.09 } }}
      >
        <header onPointerDown={(e) => !(e.target as Element).closest("button") && drags.start(e)}>
          <IconButton label="Close the settings" className="closes" onClick={closeSets}>
            <Close />
          </IconButton>
          <h1>{TABS[at].name}</h1>
          <Switcher
            className="signs-of"
            label="Settings"
            value={tab}
            set={(id) => go({ page: "settings", tab: id })}
            options={TABS.map((t) => ({
              value: t.id,
              name: t.name,
              show: (
                <>
                  {SIGNS[t.id]}
                  <span>{t.name}</span>
                </>
              ),
            }))}
          />
        </header>
        <Grows roll={roll}>
          <AnimatePresence mode="popLayout" initial={false} custom={by}>
            <motion.div
              key={tab}
              className="settings"
              custom={by}
              variants={{ from: (by: number) => ({ opacity: 0, x: by * 26 }), here: { opacity: 1, x: 0 }, to: (by: number) => ({ opacity: 0, x: by * -18, transition: { duration: 0.1 } }) }}
              initial="from"
              animate="here"
              exit="to"
              transition={{ type: "spring", stiffness: 420, damping: 38, opacity: { duration: 0.18 } }}
            >
              <PageIn tab={tab} find={sets.find} n={sets.n} />
            </motion.div>
          </AnimatePresence>
        </Grows>
      </motion.div>
    </div>
  );
}

/** As tall as what is in it, up to what there is room for. It follows when that changes. */
function Grows({ roll, children }: { roll: React.RefObject<HTMLDivElement | null>; children: ReactNode }) {
  const inner = useRef<HTMLDivElement>(null);
  const [height, setHeight] = useState<number | null>(null);
  const [away, setAway] = useState(false);
  useLayoutEffect(() => {
    const el = inner.current!;
    const seen = new ResizeObserver(() => setHeight(el.offsetHeight));
    seen.observe(el);
    setHeight(el.offsetHeight);
    return () => seen.disconnect();
  }, []);
  return (
    <motion.div ref={roll} className={cx("sets-roll", away && "away")} onScroll={(e) => setAway(e.currentTarget.scrollTop > 2)} initial={false} animate={{ height: height ?? "auto" }} transition={{ type: "spring", stiffness: 380, damping: 38 }}>
      <div ref={inner}>{children}</div>
    </motion.div>
  );
}

function PageIn({ tab, find, n }: { tab: Tab; find?: string; n: number }) {
  const w = useWorld();
  const { saveError } = useStore();
  const p = PAGES[tab];
  const [open, setOpen] = useState(unfolded.has(tab));
  // The setting the user looked for stands out for a moment.
  const [here, setHere] = useState<string | null>(null);
  useEffect(() => {
    if (!find) return;
    p.finds?.(find);
    if (p.rare?.some((c) => c.rows[find])) setOpen(true);
    setHere(find);
    const wait = window.setTimeout(() => setHere(null), 1700);
    return () => window.clearTimeout(wait);
  }, [n]);
  const first = useRef(true);
  useEffect(() => {
    if (!first.current) unfolded[open ? "add" : "delete"](tab);
    first.current = false;
  }, [open]);

  const draw = (cards: CardOf[]) =>
    cards.map((c, i) => {
      const rows = Object.entries(c.rows).filter(([, row]) => shown(row, w));
      const title = c.title && of(c.title, w);
      const note = c.note && of(c.note, w);
      if (!rows.length) return null;
      const lines = rows.map(([id, row]) => <Line key={id} id={id} row={row} here={here === id} />);
      return (
        <section key={i} className={cx("group", c.bare && "bare")}>
          {title && <h2>{title}</h2>}
          {c.bare ? lines : <div className="card">{lines}</div>}
          {note && <p className="note">{note}</p>}
        </section>
      );
    });
  const rare = (p.rare ?? []).flatMap((c) => Object.values(c.rows).filter((row) => shown(row, w)));
  const small = (name: string) => (/^(I|My)\b/.test(name) ? name : name[0].toLowerCase() + name.slice(1));
  return (
    <>
      {saveError && <Notice title="Your settings could not be saved">{saveError}</Notice>}
      {p.notices?.()}
      {draw(p.cards)}
      {rare.length > 0 && (
        <Fold name={p.more} inside={p.more ? undefined : rare.map((row) => row.title ?? of(row.name ?? "", w)).filter(Boolean).map((name, i) => (i ? small(name) : name)).join(", ")} open={open} set={setOpen}>
          {draw(p.rare!)}
        </Fold>
      )}
    </>
  );
}

export interface Found {
  id: string;
  title: string;
  /** What stands below it: "Settings · Keys", "Home · Types it". */
  where: string;
  to: Route;
}
const NAMES = { home: "Home", meetings: "Meetings", commands: "Commands" };
/** What fits to what somebody types, the best first: from the settings, and from how dictations, meetings and commands are done. */
export function findSettings(query: string, w: World): Found[] {
  const words = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return [];
  const all = (text: string) => words.every((word) => text.toLowerCase().split(/[\s–-]+/).some((x) => x.startsWith(word)));
  const rowsOf = (cards: CardOf[]) => cards.flatMap((c) => Object.entries(c.rows).map(([id, row]) => ({ id, row, title: row.title ?? of(row.name ?? "", w), above: c.title ? of(c.title, w) : "" })));
  const found = [
    ...TABS.flatMap(({ id: tab, name }) => rowsOf([...PAGES[tab].cards, ...(PAGES[tab].rare ?? [])]).map((x) => ({ ...x, where: `Settings · ${name}`, to: { page: "settings", tab, find: x.id } as Route }))),
    ...Object.values(WAYS).flatMap((way) =>
      way.steps
        .filter((s) => !s.when || s.when(w))
        .map((s) => ({ ...s, called: s.title ?? of(s.does, w) }))
        .flatMap((s) => [
          // Who does it is a choice, too.
          ...(s.job ? [{ id: s.id, row: { words: MODELS[s.job] } as Row, title: MODEL[s.job], above: s.called, where: NAMES[way.of], to: { page: way.of, how: { step: s.id } } as Route }] : []),
          ...(s.turn && !s.job ? [{ id: s.id, row: { words: "history privacy log list keep" } as Row, title: "Keep what I dictate", above: s.called, where: NAMES[way.of], to: { page: way.of, how: {} } as Route }] : []),
          ...rowsOf(s.cards ?? []).map((x) => ({ ...x, above: s.called, where: `${NAMES[way.of]} · ${s.called}`, to: { page: way.of, how: { step: s.id, find: x.id } } as Route })),
        ]),
    ),
  ];
  const once = new Set<string>();
  return found
    .filter((x) => x.title && shown(x.row, w))
    .map((x) => {
      const rest = [x.title, x.row.words, x.above, plain(x.row.hint && of(x.row.hint, w)), x.row.why ? of(x.row.why, w) : "", x.where].join(" ");
      return { ...x, score: all(x.title) ? 3 : all(rest) ? 2 : all((x.row.options ?? []).join(" ")) ? 1 : 0 };
    })
    .filter((x) => x.score)
    .sort((a, b) => b.score - a.score)
    // The microphone is the same everywhere.
    .filter((x) => !once.has(x.title) && once.add(x.title))
    .map(({ id, title, where, to }) => ({ id, title, where, to }));
}
const MODEL: Record<Job, string> = { dictation: "Model for dictation", polish: "Model for tidying up", command: "Model for commands", meeting_speech: "Model for meetings", meeting_text: "Model for summaries" };
const HEARS = `model speech to text whisper parakeet online offline local private openrouter openai groq mistral own server ai`;
const WRITES = "model ai llm thinking reasoning effort chatgpt claude gemini openrouter anthropic openai groq mistral ollama own server";
const MODELS: Record<Job, string> = { dictation: HEARS, meeting_speech: `${HEARS} transcript diarize speakers`, polish: `${WRITES} polish clean-up filler punctuation smart formatting`, command: WRITES, meeting_text: `${WRITES} summary record questions` };
