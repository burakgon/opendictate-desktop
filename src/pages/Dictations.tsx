// What was dictated into other apps, and how that works.

import { AnimatePresence, motion } from "motion/react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { Cap } from "../components/Cap";
import { Find, FIND, Marked } from "../components/Find";
import { Ask, Code, Days, Globe, Mail, Mic, More, Note, Search, Wand } from "../components/icons";
import { Issues } from "../components/Issues";
import { Page } from "../components/Page";
import { Copied, Fits, Tells, useMoment } from "../components/parts";
import { Area, Button, cx, IconButton, Link } from "../components/ui";
import { api, useEvent, type HistoryEntry, type Stats } from "../lib/api";
import { count, day, length, names, shortModel, time } from "../lib/format";
import { codeToToken, isCopilotKey, splitAccelerator } from "../lib/keys";
import { useStatus } from "../lib/live";
import { rise } from "../lib/move";
import { useNav } from "../lib/nav";
import { computer, keys } from "../lib/platform";
import { failed, say } from "../lib/say";
import { useStore } from "../lib/store";
import { howTo, shares } from "./settings/Dictation";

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

/** What kind of app it is, as far as its name tells. */
const APPS: [RegExp, (p: { size?: number }) => ReactNode][] = [
  [/mail|outlook|thunderbird|spark|superhuman/i, Mail],
  [/slack|teams|discord|messag|whatsapp|telegram|signal|element|chat|claude|copilot/i, Ask],
  [/calendar/i, Days],
  [/code|cursor|terminal|iterm|warp|ghostty|zed|intellij|storm|pycharm|sublime|vim|emacs|konsole|console/i, Code],
  [/safari|chrom|firefox|edge|\barc\b|brave|opera|vivaldi|browser/i, Globe],
  [/note|obsidian|notion|bear|word|pages|docs|craft|textedit|writer|editor/i, Note],
];
const KINDS = { dictation: "Dictated", command: "Command", action: "Quick action" };

function Said({ e, words, onDelete }: { e: HistoryEntry; words: string[]; onDelete: () => void }) {
  const [open, setOpen] = useState(false);
  const [copied, isCopied] = useMoment();
  const Icon = e.kind !== "dictation" ? Wand : (APPS.find(([name]) => name.test(e.app ?? ""))?.[1] ?? Mic);
  const other = !!e.transcript && e.transcript.trim() !== e.text.trim();
  const by = names([...new Set([e.stt_model, e.llm_model].filter(Boolean).map((m) => shortModel(m!)))]);
  return (
    <div className={cx("took", open && "open")}>
      <button type="button" className="said take" aria-label={`Copy: ${e.text}`} onClick={() => api.copy(e.text).then(isCopied, failed)}>
        <span className="glyph">
          <Icon />
        </span>
        <span>
          <span className="typed">
            <Marked text={e.text} words={words} />
          </span>
          <small>{[e.kind !== "dictation" && KINDS[e.kind], e.app, time(e.ts)].filter(Boolean).join(" · ")}</small>
        </span>
        <Copied is={copied} />
      </button>
      <Tells text={open ? "Less" : "How it was said"} at="end">
        <IconButton label={open ? "Less" : "How it was said"} aria-expanded={open} className={open ? "on" : undefined} onClick={() => setOpen(!open)}>
          <More />
        </IconButton>
      </Tells>
      <Fits>
        {open && (
          <motion.div className="turned how-said selectable" {...rise(0)}>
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
          </motion.div>
        )}
      </Fits>
    </div>
  );
}

export function Dictations({ find }: { find?: string }) {
  const { settings } = useStore();
  const { go, route } = useNav();
  const [entries, setEntries] = useState<HistoryEntry[] | null>(null);
  const [stats, setStats] = useState<Stats | null>(null);
  const [query, setQuery] = useState<string | null>(find ?? null);
  const load = () => {
    api.history().then(setEntries, console.error);
    api.stats().then(setStats, console.error);
  };
  useEffect(load, []);
  useEvent("od://history", load);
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

  const words = (query ?? "").trim().split(/\s+/).filter(Boolean);
  const shown = (entries ?? []).filter((e) => words.every((w) => `${e.text}\n${e.transcript}\n${e.app ?? ""}`.toLowerCase().includes(w.toLowerCase())));
  const days = [...new Set(shown.map((e) => day(e.ts)))];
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
            {/* Always there: the first text would jump away under the eyes of who has just spoken it. */}
            <p className="about">
              {!stats ? "\u00a0" : stats.words ? `${count(stats.words, "word")} so far` : "No words yet"}
              {saved > 600 && `, about ${length(saved)} faster than typing them`}
            </p>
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
        {!words.length && (
          <motion.section className="first-of" {...rise(1)}>
            <Try />
          </motion.section>
        )}
        {days.map((d) => (
          <motion.section key={d} {...rise(2)}>
            <h2>{d}</h2>
            <ul>
              <AnimatePresence initial={false}>
                {shown
                  .filter((e) => day(e.ts) === d)
                  .map((e) => (
                    <motion.li key={e.id} initial={{ height: 0, opacity: 0 }} animate={{ height: "auto", opacity: 1 }} exit={{ height: 0, opacity: 0 }} transition={{ type: "spring", stiffness: 380, damping: 38 }}>
                      <Said
                        e={e}
                        words={words}
                        onDelete={() => {
                          setEntries((l) => l && l.filter((x) => x.id !== e.id));
                          api.deleteHistory(e.id).catch(failed);
                        }}
                      />
                    </motion.li>
                  ))}
              </AnimatePresence>
            </ul>
          </motion.section>
        ))}
        {entries && !entries.length && (
          <motion.p className="hint after" {...rise(2)}>
            {settings.general.history_enabled ? `What you dictate appears here, only on this ${computer}.` : "What you dictate isn’t kept."} <Link onClick={() => go({ page: "settings", tab: "dictation", find: "history" })}>Settings</Link>
          </motion.p>
        )}
        {can && !shown.length && <p className="hint after">Nothing was found for “{query?.trim()}”.</p>}
        {!!shown.length && !words.length && (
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
