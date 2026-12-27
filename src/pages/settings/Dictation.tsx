import { AnimatePresence, motion } from "motion/react";
import { useRef } from "react";
import { Cap } from "../../components/Cap";
import { arrows, Pairs, Pick, Segments, Slide, Words } from "../../components/controls";
import { HotkeyRecorder, useTaking } from "../../components/HotkeyRecorder";
import { Swap } from "../../components/parts";
import { Button, cx, Keys, Notice } from "../../components/ui";
import { api, useDefaultPrompts, type HotkeyBackend, type HotkeyMode, type OutputMethod, type OverlayPosition, type PasteShortcut, type Replacement, type Settings } from "../../lib/api";
import { isCopilotKey, isModifier, sameAccelerator, sayKey, splitAccelerator, usesFnKey } from "../../lib/keys";
import { quick } from "../../lib/move";
import { useNav } from "../../lib/nav";
import { computer, isLinux, isMac, trayName } from "../../lib/platform";
import { failed } from "../../lib/say";
import { useStore } from "../../lib/store";
import { cleansUp } from "../../lib/writers";
import { Code, Instructions, useWorld, type PageOf, type World } from "./parts";

// ---------------------------------------------------------------------------------------------
// The key
// ---------------------------------------------------------------------------------------------

/** One key does both: a tap dictates, holding it gives a command. */
export const shares = (s: Settings) => s.command.enabled && sameAccelerator(s.hotkeys.dictate, s.hotkeys.command);

/** Another key for dictating. One that gives the commands as well goes on doing so. */
function setDictate(accel: string) {
  return (s: Settings) => {
    const h = s.hotkeys;
    if (sameAccelerator(h.dictate, h.command)) h.command = accel;
    h.dictate = accel;
  };
}

/** Commands get keys of their own, unless they have some. */
export function ownKeys(s: Settings) {
  if (!sameAccelerator(s.hotkeys.dictate, s.hotkeys.command)) return;
  const some = ["Ctrl+Alt+Space", "Ctrl+Alt+Shift+Space"];
  if (!isMac && !isLinux) some.reverse();
  const taken = (k: string) => [s.hotkeys.dictate, s.hotkeys.meeting].some((used) => sameAccelerator(used, k));
  s.hotkeys.command = [...some, "Ctrl+Alt+Shift+C"].find((k) => !taken(k))!;
}

/** How the key works. `where`: such as " in any app". */
export function howTo(s: Settings, where = ""): string {
  const h = s.hotkeys;
  const key = sayKey(h.dictate);
  const tap = splitAccelerator(h.dictate).length > 1 && !isCopilotKey(h.dictate) ? "Press" : "Tap";
  if (!shares(s) && h.dictate_mode === "hold") return `Hold ${key}${where} while you speak.`;
  if (!shares(s) && h.dictate_mode === "hybrid") return `${tap} ${key}${where} and speak, or hold it down while you speak.`;
  return `${tap} ${key}${where} and speak. ${tap} again when you’re done.`;
}

/** The same for a page, with the keys as they are drawn, and what else can be done with them. */
export function HowTo() {
  const { settings: s, system } = useStore();
  const h = s.hotkeys;
  const keysOf = (accel: string) => <Keys accel={accel} os={system?.environment.os} />;
  const tap = (accel: string) => (splitAccelerator(accel).length > 1 && !isCopilotKey(accel) ? "Press" : "Tap");
  const both = shares(s);
  const change = both ? <>{isCopilotKey(h.dictate) ? "double-tap" : "hold"} the key</> : <>press {keysOf(h.command)}</>;
  return (
    <span>
      {!both && h.dictate_mode === "hold" ? "Hold" : tap(h.dictate)} {keysOf(h.dictate)} in any app {!both && h.dictate_mode === "hold" ? "while you speak" : "and speak"}.
      {s.command.enabled && <> To change a text, select it, {change} and say how.</>}
    </span>
  );
}

function Picture() {
  const { settings: s, os } = useWorld();
  const open = useTaking() === "dictate";
  return (
    <div className="try bare">
      <Cap accel={s.hotkeys.dictate} os={os} on={open} />
      <div>
        <p className="lead">
          <Swap text={open ? "Press the key you want." : howTo(s)} />
        </p>
        <p className="hint">{open ? "A key on its own is best: you find it without looking." : `In any app. Your words appear ${s.output.method === "clipboard" ? "on the clipboard" : "where your cursor is"}.`}</p>
      </div>
    </div>
  );
}

function Mode() {
  const { settings: s, update } = useWorld();
  return (
    <Segments<HotkeyMode>
      label="Tap or hold"
      value={shares(s) ? "toggle" : s.hotkeys.dictate_mode}
      set={(v) =>
        update((s) => {
          // Held, the key gives commands. Now it is needed for something else.
          if (v !== "toggle" && shares(s)) ownKeys(s);
          s.hotkeys.dictate_mode = v;
        })
      }
      options={[
        { value: "toggle", name: "Tap" },
        { value: "hold", name: "Hold" },
        { value: "hybrid", name: "Either" },
      ]}
    />
  );
}
function AboutMode() {
  const { settings: s, os } = useWorld();
  const [h, both] = [s.hotkeys, shares(s)];
  if (both) return isCopilotKey(h.dictate) ? "Tap to start and stop. Double-tap for commands like “make it shorter”." : "Tap to start and stop. Hold for commands like “make it shorter”.";
  const how = { toggle: "Tap to start and stop.", hold: "It listens while you hold the key.", hybrid: "Tap to start and stop, or hold it while you speak." }[h.dictate_mode];
  return (
    <>
      {how}{" "}
      {s.command.enabled && (
        <>
          Commands have a key of their own: <Keys accel={h.command} os={os} />
        </>
      )}
    </>
  );
}

/** What keeps the shortcuts from working. */
function Notices() {
  const { settings, system } = useWorld();
  const now = system?.hotkeys;
  const h = settings.hotkeys;
  const all = [h.dictate, settings.command.enabled ? h.command : "", h.meeting].filter(Boolean);
  const alone = (accel: string) => {
    const parts = splitAccelerator(accel);
    return parts.length > 0 && parts.every(isModifier);
  };
  return (
    <>
      {now && !now.ok && (
        <Notice title="The shortcuts don’t work" action={now.backend === "portal" && <Desktop />}>
          {now.message}
        </Notice>
      )}
      {now?.backend === "portal" && all.some(alone) && (
        <Notice title="Your desktop can’t use a key on its own">Choose a combination such as Ctrl+Alt+Space, or allow OpenDictate to read the keyboard, under General.</Notice>
      )}
      {isMac && all.some(usesFnKey) && (
        <Notice plain title="macOS uses the fn key, too">
          Set System Settings → Keyboard → “Press 🌐 key to” to “Do Nothing”.
        </Notice>
      )}
    </>
  );
}
const Desktop = () => <Button onClick={() => api.openShortcutSettings().catch(failed)}>Open the desktop’s settings</Button>;

// ---------------------------------------------------------------------------------------------
// What is typed
// ---------------------------------------------------------------------------------------------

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

/** Where to choose who tidies up. Whoever comes from here wants it. */
function Tidies() {
  const { settings: s, update } = useWorld();
  const { go } = useNav();
  if (!s.dictation.polish || cleansUp(s)) return <Turned tidy={cleansUp(s)} />;
  return (
    <button
      type="button"
      className="where"
      onClick={() => {
        update((s) => void (s.dictation.polish = true));
        go({ page: "settings", tab: "models", find: "services" });
      }}
    >
      Connect ChatGPT or another service to use this <span>Choose</span>
    </button>
  );
}

function CleanUp() {
  const { settings, update } = useWorld();
  const defaults = useDefaultPrompts();
  return <Instructions label="Instructions for tidying up" value={settings.dictation.polish_prompt} original={defaults?.polish ?? ""} onChange={(v) => update((s) => void (s.dictation.polish_prompt = v))} />;
}

/** They are stored in a line, with commas in between. */
function Terms() {
  const { settings, update } = useWorld();
  const list = [...new Set(settings.dictation.vocabulary.split(/[,;\n]/).map((t) => t.trim()).filter(Boolean))];
  return <Words label="Add a name or a term" placeholder="Add a word" list={list} set={(v) => update((s) => void (s.dictation.vocabulary = v.join(", ")))} />;
}

const change = (i: number, which: 0 | 1, value: string) => (list: Replacement[]) => void (list[i][which ? "to" : "from"] = value);

// ---------------------------------------------------------------------------------------------
// While somebody speaks
// ---------------------------------------------------------------------------------------------

const overlay = (w: World) => w.system?.environment.overlay_available ?? true;
const strip = (w: World): OverlayPosition | "no" => (w.settings.general.show_overlay && overlay(w) ? w.settings.general.overlay_position : "no");
const PLACES: { value: OverlayPosition | "no"; name: string }[] = [
  { value: "bottom", name: "At the bottom" },
  { value: "top", name: "At the top" },
  { value: "no", name: "Not at all" },
];
function Places() {
  const w = useWorld();
  const now = strip(w);
  if (!overlay(w))
    return (
      <div className="line-of">
        <span className="says">
          <b>Nothing is shown while you dictate</b>
          <span className="p">Your desktop can’t keep a small window above the others without taking the keyboard away from them. There are sounds{w.settings.general.show_tray_icon ? ", and the icon in the system tray" : ""}.</span>
        </span>
      </div>
    );
  return (
    <div className="looks" role="radiogroup" aria-label="Where it is shown that OpenDictate listens" onKeyDown={arrows}>
      {PLACES.map((l) => (
        <button
          key={l.value}
          type="button"
          role="radio"
          aria-checked={now === l.value}
          tabIndex={now === l.value ? 0 : -1}
          className={cx(now === l.value && "on")}
          onClick={() =>
            w.update((s) => {
              s.general.show_overlay = l.value !== "no";
              if (l.value !== "no") s.general.overlay_position = l.value;
            })
          }
        >
          <span className={cx("shows screen", l.value)}>
            <i />
            {now === l.value && <motion.span layoutId="place" className="picked" transition={quick} />}
          </span>
          {l.name}
        </button>
      ))}
    </div>
  );
}

/** How loud the sounds are. All the way down there are none. */
function Sounds() {
  const { settings, update } = useWorld();
  const { sounds, sound_volume } = settings.audio;
  const value = sounds ? Math.round(sound_volume * 100) : 0;
  const wait = useRef<number | undefined>(undefined);
  const set = (v: number) => {
    update((s) => {
      s.audio.sounds = v > 0;
      if (v) s.audio.sound_volume = v / 100;
    });
    // To be heard once it is saved.
    window.clearTimeout(wait.current);
    if (v) wait.current = window.setTimeout(() => api.playSound("start"), 500);
  };
  return <Slide label="Sounds" value={value} shown={value ? `${value}%` : "Off"} set={set} />;
}

function Backend() {
  const { settings, update, system } = useWorld();
  return (
    <>
      {system?.hotkeys.backend === "portal" && <Desktop />}
      <Pick<HotkeyBackend>
        label="How keys are heard"
        value={settings.hotkeys.backend}
        set={(v) => update((s) => void (s.hotkeys.backend = v))}
        options={[
          { value: "auto", name: "In the best way available" },
          { value: "evdev", name: "By reading the keyboard" },
          { value: "portal", name: "Through the desktop" },
          { value: "disabled", name: "Not at all" },
        ]}
      />
    </>
  );
}

export const Dictation: PageOf = {
  tab: "dictation",
  notices: () => <Notices />,
  cards: [
    {
      rows: {
        picture: { below: () => <Picture /> },
        dictate: {
          name: "Dictation key",
          control: ({ settings: s, update, os }) => <HotkeyRecorder name="dictate" label="The key to dictate" value={s.hotkeys.dictate} os={os} onChange={(v) => update(setDictate(v))} />,
          words: "hotkey shortcut key keyboard",
        },
        mode: { name: "Tap or hold", hint: <AboutMode />, control: () => <Mode />, words: "hotkey shortcut push to talk toggle hold" },
      },
    },
    {
      rows: {
        clean: {
          name: "Tidy up what I say",
          hint: ({ settings: s }) => `Removes ums, fixes slips and adds punctuation. You can also say “new paragraph” or “make that a list”.${cleansUp(s) && s.dictation.polish_model.provider !== "local" ? " Only the text is sent." : ""}`,
          on: ({ settings: s }) => s.dictation.polish,
          turn: ({ update }, v) => update((s) => void (s.dictation.polish = v)),
          below: () => <Tidies />,
          words: "polish clean-up filler punctuation smart formatting",
        },
      },
    },
    { title: "Names and terms", note: "Always spelled the way you write them here, in dictations and in meetings.", rows: { names: { title: "Names and terms", below: () => <Terms />, words: "vocabulary dictionary words spelling misheard" } } },
    {
      title: "Text replacements",
      note: "Say a short phrase, get the full text.",
      rows: {
        replace: {
          title: "Text replacements",
          below: ({ settings: s, update }) => (
            <Pairs
              list={s.dictation.replacements}
              get={(r) => [r.from, r.to]}
              put={(i, which, v) => update((s) => change(i, which, v)(s.dictation.replacements))}
              names={["When I say", "Type"]}
              add={s.dictation.replacements.length ? "Add another" : "Add a replacement"}
              onAdd={() => update((s) => void s.dictation.replacements.push({ from: "", to: "" }))}
              onRemove={(i) => update((s) => void s.dictation.replacements.splice(i, 1))}
            />
          ),
          words: "snippet text expansion substitute",
        },
      },
    },
    {
      title: "While you dictate",
      rows: {
        strip: { title: "Where the moon appears", below: () => <Places />, words: "overlay strip position window top bottom pop-up moon" },
        sounds: { name: "Sounds", hint: "When it starts and stops listening.", control: () => <Sounds />, words: "volume beep quiet mute" },
        pause: {
          name: "Pause music and videos",
          when: () => isLinux,
          on: ({ settings: s }) => s.audio.pause_media,
          turn: ({ update }, v) => update((s) => void (s.audio.pause_media = v)),
          words: "media player mpris",
        },
      },
    },
    {
      rows: {
        history: {
          name: "Keep what I dictate",
          hint: `As a list, only on this ${computer}.`,
          on: ({ settings: s }) => s.general.history_enabled,
          turn: ({ update }, v) => update((s) => void (s.general.history_enabled = v)),
          words: "history privacy log list",
        },
      },
    },
  ],
  rare: [
    {
      rows: {
        insert: {
          name: "Insert text by",
          hint: ({ settings: s }) =>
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
          hint: "So you can keep going.",
          on: ({ settings: s }) => s.dictation.trailing_space,
          turn: ({ update }, v) => update((s) => void (s.dictation.trailing_space = v)),
          words: "trailing",
        },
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
        escape: {
          name: `${isMac ? "esc" : "Esc"} cancels`,
          hint: "While you speak. Nothing is typed then.",
          on: ({ settings: s }) => s.hotkeys.escape_cancels,
          turn: ({ update }, v) => update((s) => void (s.hotkeys.escape_cancels = v)),
          words: "escape cancel throw away",
        },
        cleanText: { name: "Instructions for tidying up", fold: true, below: () => <CleanUp />, words: "prompt polish" },
      },
    },
    {
      title: "Keys",
      rows: {
        held: {
          name: "Held counts after",
          hint: "A shorter press is a tap.",
          when: ({ settings: s }) => shares(s) || s.hotkeys.dictate_mode === "hybrid" || (s.command.enabled && s.hotkeys.command_mode === "hybrid"),
          control: ({ settings: s, update }) => <Slide label="Held counts after" value={s.hotkeys.hold_threshold_ms} min={200} max={800} step={25} shown={`${s.hotkeys.hold_threshold_ms} ms`} set={(v) => update((s) => void (s.hotkeys.hold_threshold_ms = v))} />,
          words: "threshold delay double tap",
        },
        backend: isLinux
          ? { name: "How keys are heard", hint: (w) => w.system?.hotkeys.message, control: () => <Backend />, words: "evdev portal wayland off disable" }
          : {
              name: "Listen for keys",
              hint: `Without them, the ${trayName} and other apps can still start OpenDictate.`,
              on: ({ settings: s }) => s.hotkeys.backend !== "disabled",
              turn: ({ update }, v) => update((s) => void (s.hotkeys.backend = v ? "auto" : "disabled")),
              words: "off disable shortcuts",
            },
        elsewhere: {
          name: "From other apps",
          hint: isMac ? (
            <>
              For Shortcuts, Raycast or a script: <Code>opendictate://toggle</Code> <Code>opendictate://command</Code> <Code>opendictate://meeting/call</Code> <Code>opendictate://meeting/stop</Code>
            </>
          ) : (
            <>
              For your desktop’s own shortcuts or a script: <Code>opendictate toggle</Code> <Code>opendictate command</Code> <Code>opendictate meeting call</Code> <Code>opendictate meeting stop</Code>
            </>
          ),
          words: "automation script url raycast command line cli",
        },
      },
    },
  ],
};

/** For those who only want to know the keys. */
export function useKeyOf() {
  const { settings, system } = useStore();
  return { accel: settings.hotkeys.dictate, os: system?.environment.os };
}
