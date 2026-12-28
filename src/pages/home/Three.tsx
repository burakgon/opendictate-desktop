// The three things OpenDictate does, side by side below the light. On each of them is what one takes in the hand for it: the key,
// tapped or held, and the button for meetings. The light shows the one it is about, and the key moves along with it.

import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { asksWho } from "../../components/Byline";
import { Swap } from "../../components/parts";
import { RecordIt } from "../../components/RecordIt";
import { cx, Keys } from "../../components/ui";
import { motion } from "motion/react";
import { useLight, whenLight, type What } from "../../light/Light";
import { heard } from "../../light/talk";
import { api, useEvent } from "../../lib/api";
import { doing } from "../../lib/catalog";
import { clock } from "../../lib/format";
import { sayKey } from "../../lib/keys";
import { taking, useNow, useStatus } from "../../lib/live";
import { useNav } from "../../lib/nav";
import { usePressed } from "../../lib/pressed";
import { useStore, useUsable } from "../../lib/store";
import { soft } from "../../lib/move";
import { calm, ease } from "../../lib/tick";
import { shares } from "../settings/Keys";
import type { Way } from "./Stage";

/** Pressed for longer than that, it is held. */
const HELD = 360;
/** So long the light stays with the one somebody pointed at. */
const STAYS = 900;
/** In a small window only the short ones have room. What is too much in them is left out by whoever tidies up. */
const SAID = ["{Um, |}{l|L}et’s meet on Friday at ten.", "Running{, uh,|} ten minutes late.", "On my{, uh,|} way."];
const WISHES = ["Make this shorter", "Say it in Spanish", "Make it friendlier"];
/** Nothing stands beside the light here. */
const BESIDE = 0;
/** So long a tap is, in ms. */
const TAP = 170;
/** How loud whoever dictates is. It is told a few times a second, and goes there without a jump. */
const mouth = { to: 0, now: 0, at: 0 };
const voice = () => {
  const now = performance.now();
  const dt = Math.min(0.1, (now - mouth.at) / 1000);
  mouth.at = now;
  // Up at once, and down slowly, as a voice does.
  mouth.now += (mouth.to - mouth.now) * ease(dt, mouth.to > mouth.now ? 24 : 7);
  return mouth.now;
};
/** A voice at a desk has a root mean square of about 0.05. */
const loud = (rms: number) => Math.min(1, Math.sqrt(Math.max(0, rms - 0.002) / 0.09));
const room = () => taking.level[taking.level.length - 1] ?? 0;

/** It was told once. From then on it is only told to who asks for it. */
let told = false;

/** `open`: the one that is shown below. `teaches`: whoever is new sees one after the other. */
export function Three({ open, onOpen, teaches }: { open: Way | null; onOpen: (way: Way | null) => void; teaches: boolean }) {
  const { settings: s, system } = useStore();
  const { go } = useNav();
  const real = useStatus();
  const meeting = useNow((n) => n?.id ?? null);
  const secs = useNow((n) => Math.floor(n?.secs ?? 0));
  const paused = useNow((n) => !!n?.paused);
  const os = system?.environment.os;
  const usable = useUsable();
  const tidies = s.dictation.polish && usable(doing(s, "polish"));
  const both = shares(s) || !s.command.enabled;
  const [key, other] = [s.hotkeys.dictate, both ? s.hotkeys.dictate : s.hotkeys.command];
  const [down, otherDown] = [usePressed(key), usePressed(other)];

  // Who is pointed at. It stays for a moment, so that the light doesn't flicker on the way from one to the next.
  const [near, setNear] = useState<Way | null>(null);
  const goes = useRef<number | undefined>(undefined);
  const point = (way: Way | null) => {
    window.clearTimeout(goes.current);
    if (way) setNear(way);
    else goes.current = window.setTimeout(() => setNear(null), STAYS);
  };
  useEffect(() => () => window.clearTimeout(goes.current), []);
  // The models below the light are those of the first one.
  useEffect(() => asksWho.subscribe(() => point(asksWho.value ? "dictate" : null)), []);

  // The keys in the sentences do what the real ones do.
  const [held, setHeld] = useState<Way | null>(null);
  const wait = useRef<number | undefined>(undefined);
  const speaks = real?.phase === "recording";
  useEvent<number>("od://voice", (level) => void (mouth.to = loud(level)));
  useEffect(() => void (speaks || (mouth.to = 0)), [speaks]);
  const press = (way: Way) => {
    setHeld(way);
    if (speaks) return;
    if (way === "change") return void api.trigger("command");
    if (both && s.command.enabled)
      wait.current = window.setTimeout(() => {
        wait.current = undefined;
        void api.trigger("command");
      }, HELD);
  };
  const release = (way: Way) => {
    if (held !== way) return;
    setHeld(null);
    if (way === "change" || (wait.current === undefined && !speaks && both && s.command.enabled)) return void api.trigger("stop");
    window.clearTimeout(wait.current);
    wait.current = undefined;
    void api.trigger("dictate");
  };

  const does: Way | null = speaks || real?.phase === "processing" ? (real!.mode === "dictate" ? "dictate" : "change") : null;
  // Whoever is new sees one after the other, twice. Then it rests.
  const [turn, setTurn] = useState(0);
  const ways: Way[] = s.command.enabled ? ["dictate", "change", "meeting"] : ["dictate", "meeting"];
  const alone = teaches && !near && !open && !does && !meeting && turn < ways.length * 2;
  useEffect(() => {
    if (!alone) return;
    const next = window.setTimeout(() => setTurn((n) => n + 1), 6200);
    return () => window.clearTimeout(next);
  }, [alone, turn]);
  const lit: Way = does ?? near ?? open ?? (meeting ? "meeting" : alone ? ways[turn % ways.length] : "dictate");

  const first = useRef(!told);
  useEffect(() => void (told = true), []);
  const tells = !does && !open && (!!near || alone || first.current);
  const what = useMemo<What>(() => {
    if (does && speaks) return { kind: does === "dictate" ? "speaks" : "asks", hears: voice, beside: BESIDE };
    if (lit === "meeting") return meeting ? { kind: "records", hears: room, beside: BESIDE } : { kind: "meets", near: near === "meeting" || alone, beside: BESIDE, faceless: open === "meeting" };
    const texts = lit !== "dictate" ? WISHES : tidies ? SAID : SAID.map(heard);
    return { kind: lit === "dictate" ? "speaks" : "asks", texts: tells ? texts : [], near: near === lit || alone, beside: BESIDE };
  }, [lit, does, speaks, meeting, near, alone, tells, open, tidies]);
  useLight(what);

  // While the light tells how it goes, the key does what a hand would do: a tap before and a tap after it, or held all the while.
  const [shows, setShows] = useState<Way | null>(null);
  useEffect(() => {
    let wait = 0;
    const taps = (way: Way) => () => {
      if (calm()) return;
      window.clearTimeout(wait);
      setShows(way);
      wait = window.setTimeout(() => setShows(null), TAP);
    };
    const ends = [whenLight("speaks", taps("dictate")), whenLight("writes", taps("dictate")), whenLight("asks", () => !calm() && (window.clearTimeout(wait), setShows("change"))), whenLight("does", () => setShows(null))];
    return () => (window.clearTimeout(wait), ends.forEach((end) => end()));
  }, []);
  useEffect(() => setShows(null), [lit]);

  const HOW = { toggle: "Tap", hold: "Hold", hybrid: "Tap" };
  const [dictates, commands] = [both && s.command.enabled ? "toggle" : s.hotkeys.dictate_mode, both ? "hold" : s.hotkeys.command_mode] as const;
  const cap = (way: Way, accel: string, is: boolean) => (
    <button
      type="button"
      className={cx("tap-key", (is || held === way || (shows === way && !does)) && "down", does === way && speaks && "on")}
      aria-label={sayKey(accel)}
      onPointerDown={(e) => (e.currentTarget.setPointerCapture(e.pointerId), press(way))}
      onPointerUp={() => release(way)}
      onPointerCancel={() => release(way)}
      onKeyDown={(e) => (e.key === "Enter" || e.key === " ") && !e.repeat && (e.preventDefault(), press(way))}
      onKeyUp={(e) => (e.key === "Enter" || e.key === " ") && release(way)}
    >
      <Keys accel={accel} os={os} />
    </button>
  );
  const rows: { id: Way; with: ReactNode; says: ReactNode; text: string }[] = [
    {
      id: "dictate",
      with: cap("dictate", key, down),
      says: <Swap text={does !== "dictate" ? `${HOW[dictates]} and speak` : speaks ? "Listening…" : real!.step === "polishing" ? "Tidying up…" : "Writing…"} />,
      text: does !== "dictate" ? `${dictates === "hold" ? "Let go" : "Tap again"}, and it’s typed at your cursor.` : !speaks ? "It’s typed at your cursor." : dictates === "hold" ? "Let go when you’re done." : `Tap ${sayKey(key)} when you’re done.`,
    },
    {
      id: "change",
      with: cap("change", other, otherDown && !both),
      says: <Swap text={does !== "change" ? `${HOW[commands]} to change text` : speaks ? "Say what to do" : "Working on it…"} />,
      text: does === "change" && speaks ? (commands === "hold" ? "Let go when you’re done." : `Tap ${sayKey(other)} when you’re done.`) : "Select it and say how: shorter, in Spanish.",
    },
    {
      id: "meeting",
      with: meeting ? <span className={cx("tap-rec", !paused && "is-on")}><i className="dot" /></span> : <RecordIt cap />,
      says: meeting ? <span className={cx(!paused && "is-live")}>{`${paused ? "Paused" : "Recording"} · ${clock(secs)}`}</span> : "Record a meeting",
      text: meeting ? "The summary comes when it’s over." : "In person or on a call, with a summary.",
    },
  ];
  const about = !!(near || does || open || alone);
  return (
    <div className={cx("page-top three-ways", about && "is-about")} data-ways={ways.length} onPointerLeave={() => point(null)}>
      {rows.filter((r) => ways.includes(r.id)).map((r) => (
        <div key={r.id} className={cx("one-way", r.id, lit === r.id && "lit", open === r.id && "open")} onPointerEnter={() => point(r.id)}>
          {about && lit === r.id && <motion.i layoutId="lit-way" className="lit-way" initial={{ opacity: 0 }} animate={{ opacity: 1 }} transition={soft} />}
          <button type="button" className="shows-it" aria-expanded={r.id === "meeting" && meeting ? undefined : open === r.id} aria-label={r.id === "dictate" ? "How dictation works" : r.id === "change" ? "How commands work" : meeting ? "Open the meeting" : "How meetings work"} onFocus={() => point(r.id)} onBlur={() => point(null)} onClick={() => (r.id === "meeting" && meeting ? go({ page: "meeting", id: meeting }) : onOpen(open === r.id ? null : r.id))} />
          <span className="its-tool">
            {r.with}
            <span className="show-it" aria-hidden="true">
              {r.id === "meeting" && meeting ? "Open" : open === r.id ? "Hide" : "Show me"}
            </span>
          </span>
          <h2>{r.says}</h2>
          <p>
            <Swap text={r.text} />
          </p>
        </div>
      ))}
    </div>
  );
}
