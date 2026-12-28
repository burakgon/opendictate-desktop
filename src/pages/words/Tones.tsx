// How it sounds, by where it is typed: the same sentence is another one in an e-mail than in a chat. Every row shows it.

import { AnimatePresence, motion } from "motion/react";
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { AppIcon, useApp } from "../../components/AppIcon";
import { Ask as Chat, Close, Mail as Letter, Plus, Typing } from "../../components/icons";
import { Tells } from "../../components/parts";
import { Switcher } from "../../components/Switcher";
import { IconButton, Popover } from "../../components/ui";
import { api, type AppAbout, type Tone } from "../../lib/api";
import { quick } from "../../lib/move";
import { useNav } from "../../lib/nav";
import { useStore } from "../../lib/store";

const TONES: { value: Tone; name: string }[] = [
  { value: "proper", name: "Proper" },
  { value: "natural", name: "As I speak" },
  { value: "relaxed", name: "Relaxed" },
];
const KNOWN: Record<string, string> = { mail: "E-mail", chat: "Chats", else: "Everywhere else" };
const SIGNS = { mail: <Letter size={15} />, chat: <Chat size={15} />, else: <Typing size={15} /> } as Record<string, ReactNode>;
/** The same thing said, three times. */
const SAMPLES: Record<string, Record<Tone, string>> = {
  mail: {
    proper: "Hello Ines, the file is attached. Could you please look at it by Friday? Thank you.",
    natural: "Hi Ines, the file is attached. Can you look at it by Friday? Thanks!",
    relaxed: "hey ines, file is attached. can you look at it by friday? thx",
  },
  chat: {
    proper: "I will be ten minutes late. Please start without me.",
    natural: "I’ll be ten minutes late, please start without me.",
    relaxed: "i’ll be 10 min late, start without me",
  },
  else: {
    proper: "The visit went well. They would like one list for all three places.",
    natural: "The visit went well, they want one list for all three places.",
    relaxed: "visit went well, they want one list for all 3 places",
  },
};
/** So many apps are offered, those used last first. */
const MOST = 12;
/** The apps somebody has dictated into. */
function useOften(): AppAbout[] {
  const [all, set] = useState<AppAbout[]>([]);
  useEffect(() => {
    let live = true;
    api
      .history()
      .then((h) => [...new Set(h.map((e) => e.app).filter((x): x is string => !!x))].slice(0, MOST * 2))
      .then((ids) => (ids.length ? api.appAbout(ids) : []))
      .then((apps) => live && set(apps.filter((a) => a.name !== "OpenDictate")), console.error);
    return () => void (live = false);
  }, []);
  return all;
}

/** Words that stay glide to their new place. The others come and go. */
function Turns({ text }: { text: string }) {
  const words = useMemo(() => {
    const seen = new Map<string, number>();
    return text.split(" ").map((w) => {
      const own = w.toLowerCase().replace(/[^\p{L}\p{N}’]/gu, "");
      const n = seen.get(own) ?? 0;
      seen.set(own, n + 1);
      return { key: `${own}${n}`, w };
    });
  }, [text]);
  return (
    <p className="tone-says">
      <AnimatePresence initial={false} mode="popLayout">
        {words.map(({ key, w }) => (
          <motion.span key={key} layout="position" initial={{ opacity: 0, y: 5 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, transition: { duration: 0.08 } }} transition={quick}>
            {w}
          </motion.span>
        ))}
      </AnimatePresence>
    </p>
  );
}

export function Tones() {
  const { settings: s, update } = useStore();
  const { go } = useNav();
  const all = s.dictation.tones;
  const set = (where: string, tone: Tone) => update((s) => void (s.dictation.tones.find((t) => t.where === where)!.tone = tone));
  const often = useOften();
  const left = often.filter((a) => !all.some((t) => t.where === a.id)).slice(0, MOST);
  const off = !s.dictation.polish;
  return (
    <>
      <h2>
        Style <small>The same words, right for where you type them</small>
        {left.length > 0 && (
          <Popover
            align="end"
            button={(p) => (
              <button type="button" className="pull" aria-haspopup="menu" {...p}>
                <Plus size={13} /> Another app
              </button>
            )}
          >
            {(close) =>
              left.map((a) => (
                <button key={a.id} type="button" role="menuitem" onClick={() => (close(), update((s) => void s.dictation.tones.splice(-1, 0, { where: a.id, tone: all.find((t) => t.where === (a.kind === "other" ? "else" : a.kind))?.tone ?? "natural" })))}>
                  <AppIcon id={a.id} size={20} />
                  <span>{a.name}</span>
                </button>
              ))
            }
          </Popover>
        )}
      </h2>
      {off && (
        <p className="tone-off">
          It types what it hears, because tidying up is off.{" "}
          <button type="button" className="link" onClick={() => go({ page: "home", how: { step: "tidies" } })}>
            Tidy-up model
          </button>
        </p>
      )}
      <div className="tones" data-off={off || undefined}>
        <AnimatePresence initial={false}>
          {all.map(({ where, tone }) => (
            <motion.div key={where} className="tone" initial={{ height: 0, opacity: 0 }} animate={{ height: "auto", opacity: 1 }} exit={{ height: 0, opacity: 0 }} transition={quick}>
              <One where={where} tone={tone} set={(t) => set(where, t)} forget={() => update((s) => void (s.dictation.tones = s.dictation.tones.filter((t) => t.where !== where)))} />
            </motion.div>
          ))}
        </AnimatePresence>
      </div>
    </>
  );
}

function One({ where, tone, set, forget }: { where: string; tone: Tone; set: (t: Tone) => void; forget: () => void }) {
  const app = useApp(KNOWN[where] ? null : where);
  const name = KNOWN[where] ?? app!.name;
  // An app for mail shows what a mail looks like.
  const kind = KNOWN[where] ? where : app!.kind;
  return (
    <div>
      {SIGNS[where] ? <span className="tone-any">{SIGNS[where]}</span> : <AppIcon id={where} size={28} />}
      <span className="tone-is">
        <b>{name}</b>
        <Turns text={(SAMPLES[kind] ?? SAMPLES.else)[tone]} />
      </span>
      <Switcher radio label={`Style in ${name}`} value={tone} set={set} options={TONES} />
      {!KNOWN[where] && (
        <Tells text="Like everywhere else" at="end">
          <IconButton label={`Remove ${name}`} onClick={forget}>
            <Close size={14} />
          </IconButton>
        </Tells>
      )}
    </div>
  );
}
