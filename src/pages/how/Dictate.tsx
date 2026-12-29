// A dictation: it is heard, written down, tidied up, typed and kept.

import { AnimatePresence, motion } from "motion/react";
import { useEffect, useRef, useState } from "react";
import { Pick } from "../../components/controls";
import { List, Mic, Typing } from "../../components/icons";
import { Swap } from "../../components/parts";
import { Button, cx, Keys } from "../../components/ui";
import { useLight, type What } from "../../light/Light";
import { api, errorText, useDefaultPrompts, useEvent, type Hearing, type OutputMethod, type PasteShortcut, type Playing } from "../../lib/api";
import { LANGUAGES } from "../../lib/catalog";
import { useHearing } from "../../lib/live";
import { quick } from "../../lib/move";
import { useNav } from "../../lib/nav";
import { computer, isLinux, isMac } from "../../lib/platform";
import { failed } from "../../lib/say";
import { useStore } from "../../lib/store";
import { shares } from "../settings/Keys";
import { Instructions, Unfolds, useWorld, type Row } from "../settings/parts";
import type { Way } from "./parts";

/** The microphones there are. The name of the chosen one is needed before anybody asks for the others. */
let known: { id: string; label: string }[] = [];
export function useDevices() {
  const [devices, setDevices] = useState(known);
  useEffect(() => {
    let live = true;
    api.inputDevices().then((d) => {
      known = d;
      if (live) setDevices(d);
    }, console.error);
    return () => void (live = false);
  }, []);
  return devices;
}
function Devices() {
  const { settings, update } = useWorld();
  const devices = useDevices();
  const chosen = settings.audio.input_device;
  return (
    <Pick
      label="Microphone"
      value={chosen}
      set={(v) => update((s) => void (s.audio.input_device = v))}
      options={[
        { value: "", name: "System default" },
        ...devices.map((d) => ({ value: d.id, name: d.label })),
        ...(chosen && !devices.some((d) => d.id === chosen) ? [{ value: chosen, name: chosen, hint: "Not connected" }] : []),
      ]}
    />
  );
}
/** It hears dictations, commands and meetings. */
export const MICROPHONE: Row = { name: "Microphone", title: "Choose a microphone", control: () => <Devices />, words: "input device sound airpods headset" };

/** Below this it is a quiet room. */
const FLOOR = 0.004;
/** Whoever tries it sees the large light follow their own voice. */
function Tries() {
  const { settings, system, os } = useWorld();
  const { refreshSystem } = useStore();
  const chosen = settings.audio.input_device;
  const allowed = system?.environment.microphone;
  const [on, setOn] = useState(false);
  const [works, setWorks] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const level = useRef(0);
  const spoken = useRef(0);
  const [what] = useState<What>(() => ({ kind: "speaks", hears: () => level.current }));
  useLight(on ? what : null);

  const start = async () => {
    setProblem(null);
    setWorks(false);
    spoken.current = 0;
    try {
      await api.micTest(true, chosen);
      setOn(true);
    } catch (e) {
      setOn(false);
      setProblem(errorText(e));
    }
  };
  useEffect(() => () => void api.micTest(false).catch(() => {}), []);
  // Another microphone, while this one is tried.
  const before = useRef(chosen);
  useEffect(() => {
    if (before.current !== chosen && (on || problem || works)) start();
    before.current = chosen;
  }, [chosen]);
  // After a minute it ends by itself.
  useEvent("od://mic-test-over", () => setOn(false));

  // macOS: the first test shows the permission prompt; carry on once it is answered.
  const waiting = !on && !!problem && allowed === "undetermined";
  useEffect(() => {
    if (!waiting) return;
    const id = window.setInterval(refreshSystem, 1000);
    return () => window.clearInterval(id);
  }, [waiting, refreshSystem]);
  const was = useRef(allowed);
  useEffect(() => {
    if (was.current === "undetermined" && allowed === "granted" && problem) start();
    was.current = allowed;
  }, [allowed]);

  useEvent<number>("od://mic-level", (v) => {
    // Quickly up, slowly down: the way a voice is heard.
    const now = v < FLOOR ? 0 : Math.min(1, Math.sqrt(v) * 3.2);
    level.current = now > level.current ? now : level.current * 0.86 + now * 0.14;
    if (now > 0.2 && ++spoken.current === 12) setWorks(true);
  });
  useEffect(() => {
    if (!on) level.current = 0;
  }, [on]);

  const denied = os === "macos" && (allowed === "denied" || allowed === "restricted");
  const [title, text] = on
    ? works
      ? ["It hears you", "The light follows your voice."]
      : ["Say something", "The light follows your voice."]
    : denied
      ? ["OpenDictate may not listen", "Allow it under Microphone in System Settings."]
      : problem
        ? waiting
          ? ["macOS asks for your permission", "Allow it, and say something."]
          : ["That didn’t work", problem]
        : works
          ? ["Your microphone works", "It has stopped listening."]
          : ["Does it hear you?", "Speak, and watch the light."];
  return (
    <div className="line-of">
      <span className="says">
        <b>
          <Swap text={title} />
        </b>
        <span className="p">
          <Swap text={text} />
        </span>
      </span>
      <div className="does">
        {denied ? (
          <Button onClick={() => api.openPrivacySettings("microphone").catch(failed)}>Open System Settings</Button>
        ) : (
          !waiting && (
            <Button onClick={() => (on ? (setOn(false), api.micTest(false).catch(() => {})) : start())}>
              <Swap text={on ? "Stop" : problem || works ? "Try again" : "Try it"} />
            </Button>
          )
        )}
      </div>
    </div>
  );
}

/** To keep out what is played, OpenDictate has to hear it. What that takes, where it can't yet. */
const TAKES: Partial<Record<Hearing, [title: string, text: string]>> = {
  undetermined: ["macOS asks you first", "OpenDictate has to hear what this Mac plays to keep it out."],
  denied: ["macOS doesn’t allow it yet", "Switch it on under Screen & System Audio Recording."],
  unsupported: isMac ? ["It needs macOS 14.4 or later", "You can have this Mac muted while you speak instead."] : ["It needs parec", "You find it in the package pulseaudio-utils or libpulse."],
};
function HearsPlaying() {
  const state = useHearing();
  const takes = state && TAKES[state];
  // It goes away as it was, once it is allowed.
  const last = useRef(takes);
  if (takes) last.current = takes;
  const [title, text] = takes || last.current || ["", ""];
  return (
    <Unfolds open={!!takes}>
      <div className="line-of">
        <span className="says">
          <b>{title}</b>
          <span className="p">{text}</span>
        </span>
        <div className="does">
          {state === "undetermined" && <Button onClick={() => api.requestPermission("system_audio").catch(failed)}>Allow…</Button>}
          {state === "denied" && <Button onClick={() => api.openPrivacySettings("system_audio").catch(failed)}>Open System Settings</Button>}
        </div>
      </div>
    </Unfolds>
  );
}

/** The key is chosen on the keyboard, in the settings: one key does two things. */
export function Starts({ of }: { of: "dictate" | "commands" }) {
  const { settings: s, os } = useWorld();
  const { go } = useNav();
  const off = of === "commands" && !s.command.enabled;
  return (
    <>
      {!off && <Keys accel={of === "dictate" || shares(s) ? s.hotkeys.dictate : s.hotkeys.command} os={os} />}
      <Button onClick={() => go({ page: "settings", tab: "keys", find: of })}>{off ? "Switch on…" : "Change…"}</Button>
    </>
  );
}

export const SPOKEN = LANGUAGES.map((l) => ({ value: l.code, name: l.code === "auto" ? "Detect automatically" : l.name }));

/** One sentence as it is said, and as it is typed. Without the second, it is left out. */
const SAMPLE: [string, string?][] = [["Um,"], ["can", "Can"], ["we,", "we"], ["uh,"], ["meet", "meet"], ["on", "on"], ["Tuesday,"], ["no"], ["wait,"], ["Wednesday", "Wednesday"], ["at", "at"], ["ten?", "ten?"]];
/** What is said, and what is typed of it. `step`: 0 it is being said, 1 all of it was, 2 what is too
 *  much is crossed out, 3 it is typed. Without it, everything is there. */
export function Turned({ tidy, step }: { tidy: boolean; step?: number }) {
  const at = step ?? 3;
  const comes = (i: number, by: number) => (step === undefined ? quick : { ...quick, opacity: { duration: 0.24, delay: i * by } });
  return (
    <div className="turned">
      <span className="label">You say</span>
      <p className={cx("as-said", tidy && at > 1 && "on")}>
        {SAMPLE.map(([say, type], i) => (
          <motion.span key={i} className={cx(!type && "drop")} initial={step === undefined ? false : { opacity: 0 }} animate={{ opacity: 1 }} transition={comes(i, 0.17)}>
            {say}
          </motion.span>
        ))}
      </p>
      <span className="label">It types</span>
      <p className="as-typed">
        <AnimatePresence initial={false} mode="popLayout">
          {at > 2 &&
            SAMPLE.map(
              ([say, type], i) =>
                (type || !tidy) && (
                  <motion.span key={i} layout="position" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0, transition: { duration: 0.14 } }} transition={comes(i, 0.034)}>
                    {tidy ? type : say}
                  </motion.span>
                ),
            )}
        </AnimatePresence>
      </p>
    </div>
  );
}

function CleanUp() {
  const { settings, update } = useWorld();
  const defaults = useDefaultPrompts();
  return <Instructions label="Instructions for tidying up" value={settings.dictation.polish_prompt} original={defaults?.polish ?? ""} onChange={(v) => update((s) => void (s.dictation.polish_prompt = v))} />;
}

function ToStyle() {
  const { go } = useNav();
  return <Button onClick={() => go({ page: "words", find: "style" })}>Choose…</Button>;
}

export const Dictate: Way = {
  of: "home",
  title: "How a dictation is written",
  steps: [
    {
      id: "hears",
      does: "Hears you",
      sign: <Mic size={15} />,
      says: ({ microphone }) => (microphone ? `through ${microphone}` : "through your microphone"),
      cards: [
        {
          rows: {
            mic: MICROPHONE,
            language: {
              name: "I speak",
              title: "The language you speak",
              why: "Choosing the language makes it a little faster and more accurate.",
              control: ({ settings: s, update }) => <Pick label="The language you speak" value={s.dictation.language || "auto"} set={(v) => update((s) => void (s.dictation.language = v))} options={SPOKEN} />,
              words: "language",
              options: LANGUAGES.map((l) => l.name),
            },
            test: { title: "Test the microphone", below: () => <Tries />, words: "try level hear" },
          },
        },
        {
          rows: {
            key: { name: "Starts with", title: "Key to dictate", control: () => <Starts of="dictate" />, words: "hotkey shortcut key" },
            longest: {
              name: "Stop automatically",
              control: ({ settings: s, update }) => (
                <Pick
                  label="Stop automatically"
                  value={String(s.audio.max_seconds)}
                  set={(v) => update((s) => void (s.audio.max_seconds = Number(v)))}
                  options={[60, 180, 300, 600, 1200].map((n) => ({ value: String(n), name: n === 60 ? "After 1 minute" : `After ${n / 60} minutes` }))}
                />
              ),
              words: "limit maximum length",
            },
            trim: {
              name: "Skip silence",
              why: "What you don’t say before and after is left out, so it’s faster.",
              on: ({ settings: s }) => s.audio.trim_silence,
              turn: ({ update }, v) => update((s) => void (s.audio.trim_silence = v)),
              words: "trim silence pauses",
            },
            playing: {
              name: "Music and videos",
              title: "Music and videos while I speak",
              why: ({ settings: s }) =>
                ({
                  left_out: `They play on, and only your words are typed. What this ${computer} plays is compared with what your microphone hears, and isn’t kept.`,
                  muted: `This ${computer} is silent while you speak. In a call, or while a meeting is recorded, it isn’t.`,
                  paused: "They go on as soon as you are done.",
                  heard: "If your microphone hears them, their words may be typed with yours.",
                })[s.audio.playing],
              control: ({ settings: s, update }) => (
                <Pick<Playing>
                  label="Music and videos"
                  value={s.audio.playing}
                  set={(v) => update((s) => void (s.audio.playing = v))}
                  options={[
                    { value: "left_out", name: "Keep out of the text", hint: "They play on" },
                    { value: "muted", name: "Mute while I speak" },
                    ...(isLinux ? [{ value: "paused" as const, name: "Pause while I speak" }] : []),
                    { value: "heard", name: "Do nothing", hint: "Their words may be typed, too" },
                  ]}
                />
              ),
              below: ({ settings: s }) => s.audio.playing === "left_out" && <HearsPlaying />,
              words: "background noise sound speakers youtube spotify film podcast pause mute media player mpris",
              options: ["Keep out of the text", "Mute while I speak"],
            },
          },
        },
      ],
    },
    {
      id: "writes",
      does: "Writes it down",
      job: "dictation",
      called: "Speech model",
      cards: [
        {
          rows: {
            live: {
              name: "Show the words while I speak",
              why: ({ settings: s, usable }) =>
                usable({ provider: "local" }) ? "They appear in the strip. What is typed comes at the end, tidied up."
                : s.dictation.live_online ? "They come from your online model, so what you say is sent and paid for twice. A model on this computer does it for free."
                : "It needs a model on this computer. An online one can do it too, but then what you say is sent and paid for twice.",
              // With a model of this computer it costs nothing. Anything else has to be wanted.
              on: ({ settings: s, usable }) => s.dictation.live && (usable({ provider: "local" }) || s.dictation.live_online),
              turn: ({ update, usable }, v) =>
                update((s) => {
                  s.dictation.live = v;
                  if (!usable({ provider: "local" })) s.dictation.live_online = v;
                }),
              words: "live streaming preview strip",
            },
          },
        },
      ],
    },
    {
      id: "tidies",
      does: "Tidies it up",
      job: "polish",
      called: "Tidy-up model",
      about: "Takes out the ums, fixes slips and adds punctuation. You can also say “new paragraph” or “make that a list”.",
      on: ({ settings: s }) => s.dictation.polish,
      turn: ({ update }, v) => update((s) => void (s.dictation.polish = v)),
      cards: [{ rows: { style: { name: "Style", why: "Proper in e-mail, relaxed in chats.", control: () => <ToStyle />, words: "tone formal casual app" }, cleanText: { name: "Instructions for tidying up", fold: true, below: () => <CleanUp />, words: "prompt polish" } } }],
    },
    {
      id: "types",
      does: ({ settings: s }) => (s.output.method === "clipboard" ? "Copies it" : "Types it"),
      sign: <Typing size={15} />,
      says: ({ settings: s }) => (s.output.method === "clipboard" ? "for you to paste" : "where your cursor is"),
      cards: [
        {
          rows: {
            insert: {
              name: "Insert text by",
              why: ({ settings: s }) =>
                ({
                  paste: "Quick, and works in every language.",
                  type: isLinux ? "Key by key. On Linux, what can’t be typed is pasted." : "Key by key. Leaves the clipboard alone, but is slower for long texts.",
                  clipboard: "You paste it yourself.",
                })[s.output.method],
              control: ({ settings: s, update }) => (
                <Pick<OutputMethod>
                  label="Insert text by"
                  value={s.output.method}
                  set={(v) => update((s) => void (s.output.method = v))}
                  options={[
                    { value: "paste", name: "Pasting" },
                    { value: "type", name: "Typing" },
                    { value: "clipboard", name: "Copying only" },
                  ]}
                />
              ),
              words: "paste type clipboard output",
            },
            pasteWith: {
              name: "Paste with",
              when: ({ settings: s }) => s.output.method === "paste",
              control: ({ settings: s, update }) => (
                <Pick<PasteShortcut>
                  label="Paste with"
                  value={isMac && s.output.paste_shortcut !== "ctrl_shift_v" ? "auto" : s.output.paste_shortcut}
                  set={(v) => update((s) => void (s.output.paste_shortcut = v))}
                  options={
                    isMac
                      ? [
                          { value: "auto", name: "⌘V" },
                          { value: "ctrl_shift_v", name: "⇧⌘V", hint: "Without formatting" },
                        ]
                      : [
                          { value: "auto", name: "Whatever the app expects" },
                          { value: "ctrl_v", name: "Ctrl+V" },
                          { value: "ctrl_shift_v", name: "Ctrl+Shift+V", hint: "For terminals" },
                          { value: "shift_insert", name: "Shift+Insert" },
                        ]
                  }
                />
              ),
              words: "ctrl v terminal shortcut",
            },
            back: {
              name: "Restore what I had copied",
              when: ({ settings: s }) => s.output.method !== "clipboard",
              on: ({ settings: s }) => s.output.restore_clipboard,
              turn: ({ update }, v) => update((s) => void (s.output.restore_clipboard = v)),
              words: "clipboard put back",
            },
            space: {
              name: "Add a space at the end",
              why: "So you can keep going.",
              on: ({ settings: s }) => s.dictation.trailing_space,
              turn: ({ update }, v) => update((s) => void (s.dictation.trailing_space = v)),
              words: "trailing",
            },
          },
        },
      ],
    },
    {
      id: "keeps",
      does: "Keeps it",
      sign: <List size={15} />,
      says: ({ settings: s }) => (s.general.history_enabled ? "in the list below" : "nowhere else"),
      on: ({ settings: s }) => s.general.history_enabled,
      turn: ({ update }, v) => update((s) => void (s.general.history_enabled = v)),
      cards: [
        {
          rows: {
            sound: {
              name: "Keep the sound, too",
              why: "To listen to it again, or have it written down by another model.",
              control: ({ settings: s, update }) => (
                <Pick
                  label="Keep the sound"
                  value={String(s.dictation.keep_sound_days)}
                  set={(v) => update((s) => void (s.dictation.keep_sound_days = Number(v)))}
                  options={[
                    { value: "0", name: "Don’t keep it" },
                    { value: "7", name: "For 7 days" },
                    { value: "30", name: "For 30 days" },
                  ]}
                />
              ),
              words: "audio recording keep retention",
            },
          },
        },
      ],
    },
  ],
};
