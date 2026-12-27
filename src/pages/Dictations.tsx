// What was dictated into other apps, and how that works.

import { motion } from "motion/react";
import { memo, startTransition, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Cap } from "../components/Cap";
import { Find, FIND, Marked, wordsOf } from "../components/Find";
import { More, Search } from "../components/icons";
import { Issues } from "../components/Issues";
import { Page } from "../components/Page";
import { Copied, Tells, useMoment } from "../components/parts";
import { Area, Button, cx, IconButton, Link } from "../components/ui";
import { api, useEvent, type HistoryEntry, type Stats } from "../lib/api";
import { count, day, length, names, shortModel, time } from "../lib/format";
import { codeToToken, isCopilotKey, splitAccelerator } from "../lib/keys";
import { useStatus } from "../lib/live";
import { rise, room } from "../lib/move";
import { useNav } from "../lib/nav";
import { computer, keys } from "../lib/platform";
import { failed, say } from "../lib/say";
import { useStore } from "../lib/store";
import { HowTo, howTo, shares } from "./settings/Dictation";

/** Whether the keys are held down, as long as this window sees them. */
function usePressed(accel: string): boolean {
  const [down, setDown] = useState(false);
  useEffect(() => {
    const held = new Set<string>();
    const wanted = splitAccelerator(accel);
    const look = () => setDown(wanted.length > 0 && wanted.every((w) => [...held].some((h) => h === w || h.replace(/^(Left|Right)/, "") === w)));
    const key = (is: boolean) => (e: KeyboardEvent) => {
      const token = codeToToken(e.code);
      if (!token) return;
      if (is) held.add(token);
      else held.delete(token);
      look();
    };
    const [on, off] = [key(true), key(false)];
    const none = () => (held.clear(), look());
    window.addEventListener("keydown", on, true);
    window.addEventListener("keyup", off, true);
    window.addEventListener("blur", none);
    return () => {
      window.removeEventListener("keydown", on, true);
      window.removeEventListener("keyup", off, true);
      window.removeEventListener("blur", none);
    };
  }, [accel]);
  return down;
}

/** The key, and a place to try it. What is said is typed there as in any other app. `first`: at the
 *  first start. */
export function Try({ first }: { first?: boolean }) {
  const { settings: s, system } = useStore();
  const status = useStatus();
  const [text, setText] = useState("");
  const field = useRef<HTMLTextAreaElement>(null);
  const down = usePressed(s.hotkeys.dictate);
  const on = status?.phase === "recording" ? (status.mode === "command" ? "command" : true) : false;
  // Without the permission to type, a text is only copied. In here it can appear all the same.
  useEvent<HistoryEntry | null>("od://history", (e) => {
    if (e && !e.inserted && document.hasFocus() && document.activeElement === field.current) setText((t) => (t.trim() ? `${t.trimEnd()} ` : "") + e.text);
  });
  const tap = () => {
    field.current?.focus();
    api.trigger("dictate").catch(failed);
  };
  const also = shares(s) ? (isCopilotKey(s.hotkeys.dictate) ? "double-tap the key" : "hold the key") : null;
  return (
    <div className="try">
      <Cap accel={s.hotkeys.dictate} os={system?.environment.os} on={on} down={down} label={on ? "Stop" : "Try it"} onClick={tap} />
      <div>
        <p className="lead">{howTo(s, first ? "" : " in any app")}</p>
        <Area ref={field} minRows={1} autoFocus={first} className={cx("field", on && "on")} value={text} placeholder="Your words appear here" aria-label="Try it here" onChange={(e) => setText(e.target.value)} />
        {!first && s.command.enabled && also && <p className="hint">To change a text, select it, {also} and say how.</p>}
      </div>
    </div>
  );
}

const KINDS = { dictation: "", command: "Command", action: "Quick action" };

/** One text. What can be done with it is only there when somebody comes near: there are hundreds of them. `fresh`: it has
 *  just been said. */
const Said = memo(function Said({ e, words, fresh, onDelete }: { e: HistoryEntry; words: string[]; fresh: boolean; onDelete: (id: number) => void }) {
  const row = useRef<HTMLLIElement>(null);
  const more = useRef<HTMLDivElement>(null);
  const [near, setNear] = useState(false);
  const [open, setOpen] = useState(false);
  const [copied, isCopied] = useMoment();
  useLayoutEffect(() => void (fresh && room(row.current)), []);
  useLayoutEffect(() => void (open && room(more.current)), [open]);
  const about = [KINDS[e.kind], e.app].filter(Boolean).join(" · ");
  const comes = () => setNear(true);
  return (
    <li ref={row}>
      <div className={cx("took", open && "open")} onPointerEnter={comes} onFocus={comes}>
        <button type="button" className="take" aria-label={`Copy: ${e.text}`} onClick={() => api.copy(e.text).then(isCopied, failed)}>
          <time>{time(e.ts)}</time>
          <span>
            <span className="typed">
              <Marked text={e.text} words={words} />
            </span>
            {about && <small>{about}</small>}
          </span>
        </button>
        {near && (
          <span className="near">
            <Copied is={copied} />
            <Tells text={open ? "Less" : "How it was said"} at="end">
              <IconButton label={open ? "Less" : "How it was said"} aria-expanded={open} className={open ? "on" : undefined} onClick={() => (open ? void room(more.current, true).then(() => setOpen(false)) : setOpen(true))}>
                <More />
              </IconButton>
            </Tells>
          </span>
        )}
        {open && (
          <div ref={more}>
            <Details e={e} onDelete={() => void room(row.current, true).then(() => onDelete(e.id))} />
          </div>
        )}
      </div>
    </li>
  );
});

/** What was said, what it was about, and how long it took. */
function Details({ e, onDelete }: { e: HistoryEntry; onDelete: () => void }) {
  const other = !!e.transcript && e.transcript.trim() !== e.text.trim();
  const by = names([...new Set([e.stt_model, e.llm_model].filter(Boolean).map((m) => shortModel(m!)))]);
  return (
    <div className="turned how-said selectable">
      {other && (
        <>
          <span className="label">{e.kind === "action" ? "Asked for" : "You said"}</span>
          <p>{e.transcript}</p>
        </>
      )}
      {e.selection && (
        <>
          <span className="label">Selected</span>
          <p>{e.selection}</p>
        </>
      )}
      <span className="label">Took</span>
      <p>
        {e.audio_secs > 0 && `${length(e.audio_secs)} of speech, `}
        {(e.latency_ms / 1000).toFixed(1)} s until it was typed{by && `, by ${by}`}
      </p>
      <div className="acts">
        {other && <Button onClick={() => api.copy(e.transcript).then(() => say("Copied"), failed)}>Copy what was said</Button>}
        <Button bad onClick={onDelete}>
          Delete
        </Button>
      </div>
    </div>
  );
}

/** How many are drawn at first, and how many more when their end comes near. */
const FIRST = 30;
const MORE = 60;
/** As many as there were when the page was left: it comes back as it was. */
let drawn = FIRST;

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

/** Whoever has done it that often doesn't need to be shown. */
const KNOWS = 5;

export function Dictations({ find }: { find?: string }) {
  const { settings } = useStore();
  const { go, route } = useNav();
  const [entries, setEntries] = useState<HistoryEntry[] | null>(null);
  const [stats, setStats] = useState<Stats | null>(null);
  const [query, setQuery] = useState<string | null>(find ?? null);
  const [many, setMany] = useState(drawn);
  /** It is new here. That doesn't change under the eyes of who is just trying it. */
  const [learns, setLearns] = useState(false);
  const fresh = useRef(new Set<number>());
  const load = () => void api.history().then(setEntries, console.error);
  const sum = () => void api.stats().then((s) => (setStats(s), setLearns((l) => l || s.dictations + s.commands < KNOWS)), console.error);
  useEffect(() => (load(), sum()), []);
  useEvent<HistoryEntry | null>("od://history", (e) => {
    sum();
    // Where nothing is kept, it isn't there the next time either.
    if (!e || !settings.general.history_enabled) return load();
    fresh.current.add(e.id);
    setEntries((l) => [e, ...(l ?? []).filter((x) => x.id !== e.id)]);
  });
  useEffect(() => {
    if (find) setQuery(find);
  }, [route]);
  const can = !!entries?.length;
  useEffect(() => {
    if (!can || query !== null) return;
    const open = (e: Event) => {
      e.preventDefault();
      setQuery("");
    };
    window.addEventListener(FIND, open);
    return () => window.removeEventListener(FIND, open);
  }, [can, query !== null]);

  const words = useMemo(() => wordsOf(query ?? ""), [query]);
  const shown = useMemo(() => {
    const low = words.map((w) => w.toLowerCase());
    return (entries ?? []).filter((e) => !low.length || low.every((w) => `${e.text}\n${e.transcript}\n${e.app ?? ""}`.toLowerCase().includes(w)));
  }, [entries, words]);
  useEffect(() => void (drawn = many), [many]);
  const days = useMemo(() => {
    const all: { day: string; list: HistoryEntry[] }[] = [];
    for (const e of shown.slice(0, many)) {
      const on = day(e.ts);
      if (all[all.length - 1]?.day !== on) all.push({ day: on, list: [] });
      all[all.length - 1].list.push(e);
    }
    return all;
  }, [shown, many]);
  const remove = useCallback((id: number) => {
    setEntries((l) => l && l.filter((x) => x.id !== id));
    api.deleteHistory(id).catch(failed);
  }, []);
  // Typing takes about 40 words a minute.
  const saved = stats ? (stats.words / 40) * 60 - stats.audio_secs : 0;
  const empty = async () => {
    if (!(await api.confirm("Delete all dictations?", "The list is emptied. Meetings stay.", "Delete All"))) return;
    try {
      await api.clearHistory();
      load();
      say("Deleted");
    } catch (e) {
      failed(e);
    }
  };
  return (
    <Page name="dictations">
      <article className="page">
        <motion.header className="title" {...rise(0)}>
          <div>
            <h1>Dictation</h1>
            {!learns && (
              <p className="about">
                <HowTo />
              </p>
            )}
          </div>
          {can &&
            (query === null ? (
              <Tells text="Search" keys={keys("F")} at="end">
                <IconButton label="Search dictations" onClick={() => setQuery("")}>
                  <Search />
                </IconButton>
              </Tells>
            ) : (
              <Find value={query} onChange={setQuery} placeholder="Search dictations" onClose={() => setQuery(null)} />
            ))}
        </motion.header>
        <Issues page="dictations" />
        {learns && !words.length && (
          <motion.section className="first-of" {...rise(1)}>
            <Try />
          </motion.section>
        )}
        <motion.div {...rise(2)}>
          {days.map((d, i) => (
            <section key={d.day} className="day">
              <h2>
                {d.day}
                {/* What all of it was good for */}
                {!i && !words.length && !!stats?.words && (
                  <small>
                    {count(stats.words, "word")}
                    {saved > 600 && `, ${length(saved)} faster than typing`}
                  </small>
                )}
              </h2>
              <ul>
                {d.list.map((e) => (
                  <Said key={e.id} e={e} words={words} fresh={fresh.current.has(e.id)} onDelete={remove} />
                ))}
              </ul>
            </section>
          ))}
        </motion.div>
        {shown.length > many && <End key={many} onNear={() => startTransition(() => setMany((n) => n + MORE))} />}
        {entries && !entries.length && (
          <motion.p className="hint after" {...rise(2)}>
            {settings.general.history_enabled ? `What you dictate appears here, only on this ${computer}.` : "What you dictate isn’t kept."} <Link onClick={() => go({ page: "settings", tab: "dictation", find: "history" })}>Settings</Link>
          </motion.p>
        )}
        {can && !shown.length && <p className="hint after">Nothing was found for “{query?.trim()}”.</p>}
        {!!shown.length && shown.length <= many && !words.length && (
          <p className="after">
            <button type="button" className="text-button" onClick={empty}>
              Delete all…
            </button>
          </p>
        )}
      </article>
    </Page>
  );
}
