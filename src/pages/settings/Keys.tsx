// The keys: which ones, and what they do. The keyboard is drawn as it lies there; a key is chosen by pressing it, or by
// clicking it in the picture.

import { AnimatePresence, motion } from "motion/react";
import { useEffect, useState } from "react";
import { Pick, Slide } from "../../components/controls";
import { HotkeyRecorder, take, useTaking } from "../../components/HotkeyRecorder";
import { isOnIt, Keyboard } from "../../components/Keyboard";
import { Swap } from "../../components/parts";
import { Button, Keys as Caps, Notice, Text } from "../../components/ui";
import { api, type HotkeyBackend, type HotkeyMode, type Settings } from "../../lib/api";
import { isCopilotKey, isModifier, sameAccelerator, sayKey, splitAccelerator, usesFnKey } from "../../lib/keys";
import { quick } from "../../lib/move";
import { isLinux, isMac, trayName } from "../../lib/platform";
import { usePressed } from "../../lib/pressed";
import { failed } from "../../lib/say";
import { Code, useWorld, type PageOf } from "./parts";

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
function ownKeys(s: Settings) {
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

/** What each of them listens to: shown by its light. */
function Board() {
  const { settings: s, update, os } = useWorld();
  const taking = useTaking();
  const h = s.hotkeys;
  const both = shares(s);
  const [dictate, command] = [usePressed(h.dictate), usePressed(h.command)];
  const shown = isOnIt(h.dictate);
  const says = taking ? "Press the key you want, or click it" : both ? `Tap it to dictate. ${isCopilotKey(h.dictate) ? "Double-tap" : "Hold"} it for commands.` : howTo(s);
  return (
    <div className="board">
      <Keyboard
        unit={36}
        lit={{ accel: shown ? h.dictate : "", down: dictate, is: dictate ? "words" : undefined }}
        also={s.command.enabled && !both ? { accel: h.command, down: command, is: "command" } : undefined}
        asks={!!taking}
        // Only a key of its own is found without looking.
        onChoose={(k) => {
          if (taking === "command") update((s) => void (s.hotkeys.command = k));
          else if (taking === "meeting") return;
          else update(setDictate(k));
          take(null);
        }}
      />
      <p>
        <Swap text={says} />
        {!shown && !taking && <Caps accel={h.dictate} os={os} />}
      </p>
    </div>
  );
}

const MODES: { value: HotkeyMode; name: string; hint: string }[] = [
  { value: "toggle", name: "Tap", hint: "and tap again" },
  { value: "hold", name: "Hold", hint: "while you speak" },
  { value: "hybrid", name: "Either", hint: "tap or hold" },
];
function Mode() {
  const { settings: s, update } = useWorld();
  return (
    <Pick<HotkeyMode>
      label="How the key for dictation works"
      value={shares(s) ? "toggle" : s.hotkeys.dictate_mode}
      set={(v) =>
        update((s) => {
          // Held, the key gives commands. Now it is needed for something else.
          if (v !== "toggle" && shares(s)) ownKeys(s);
          s.hotkeys.dictate_mode = v;
        })
      }
      options={MODES}
    />
  );
}

type Whose = "same" | "own" | "off";
/** Whether there are commands, and which key they have. */
function Command() {
  const { settings: s, update, os } = useWorld();
  const now: Whose = !s.command.enabled ? "off" : shares(s) ? "same" : "own";
  return (
    <>
      <AnimatePresence initial={false} mode="popLayout">
        {now === "own" && (
          <motion.span key="own" className="does" initial={{ opacity: 0, x: 14 }} animate={{ opacity: 1, x: 0 }} exit={{ opacity: 0, x: 14, transition: { duration: 0.1 } }} transition={quick}>
            <HotkeyRecorder name="command" label="The key for commands" value={s.hotkeys.command} os={os} onChange={(v) => update((s) => void (s.hotkeys.command = v))} />
            <Pick<HotkeyMode> label="How the key for commands works" value={s.hotkeys.command_mode} set={(v) => update((s) => void (s.hotkeys.command_mode = v))} options={MODES} />
          </motion.span>
        )}
      </AnimatePresence>
      <Pick<Whose>
        label="The key for commands"
        value={now}
        set={(v) =>
          update((s) => {
            s.command.enabled = v !== "off";
            if (v === "own") return ownKeys(s);
            if (v === "off") return;
            // Held, it gives commands. Tapped, it dictates.
            s.hotkeys.command = s.hotkeys.dictate;
            if (s.hotkeys.dictate_mode === "hold") s.hotkeys.dictate_mode = "hybrid";
          })
        }
        options={[
          { value: "same", name: isCopilotKey(s.hotkeys.dictate) ? "Double-tap the same key" : "Hold the same key" },
          { value: "own", name: now === "own" ? "Another key" : "Another key…" },
          { value: "off", name: "No commands" },
        ]}
      />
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

/** Written down when whoever types is done with it. */
function Word() {
  const { settings: s, update } = useWorld();
  const [text, setText] = useState(s.command.trigger_word);
  useEffect(() => setText(s.command.trigger_word), [s.command.trigger_word]);
  return <Text value={text} placeholder="None" aria-label="Command word" onChange={(e) => (setText(e.target.value), update((s) => void (s.command.trigger_word = e.target.value)))} />;
}

export const Keys: PageOf = {
  tab: "keys",
  notices: () => <Notices />,
  cards: [
    {
      rows: {
        picture: { below: () => <Board /> },
        dictate: {
          name: "Dictation",
          title: "Key to dictate",
          control: ({ settings: s, update, os }) => (
            <>
              <HotkeyRecorder name="dictate" label="The key to dictate" value={s.hotkeys.dictate} os={os} onChange={(v) => update(setDictate(v))} />
              <Mode />
            </>
          ),
          words: "hotkey shortcut key keyboard dictation push to talk toggle tap hold",
        },
        commands: {
          name: "Commands",
          title: "Key for commands",
          control: () => <Command />,
          words: "hotkey shortcut key keyboard voice command off on",
        },
        meetingKey: {
          name: "Record a meeting",
          title: "Key to record a meeting",
          control: ({ settings: s, update, os }) => <HotkeyRecorder allowNone name="meeting" label="The key to record a meeting" value={s.hotkeys.meeting} os={os} onChange={(v) => update((s) => void (s.hotkeys.meeting = v))} />,
          words: "hotkey shortcut key call",
        },
      },
    },
  ],
  rare: [
    {
      rows: {
        escape: {
          name: `${isMac ? "esc" : "Esc"} cancels`,
          why: "While you speak. Nothing is typed then.",
          on: ({ settings: s }) => s.hotkeys.escape_cancels,
          turn: ({ update }, v) => update((s) => void (s.hotkeys.escape_cancels = v)),
          words: "escape cancel throw away",
        },
        held: {
          name: "Held counts after",
          why: "A shorter press is a tap.",
          when: ({ settings: s }) => shares(s) || s.hotkeys.dictate_mode === "hybrid" || (s.command.enabled && s.hotkeys.command_mode === "hybrid"),
          control: ({ settings: s, update }) => <Slide label="Held counts after" value={s.hotkeys.hold_threshold_ms} min={200} max={800} step={25} shown={`${s.hotkeys.hold_threshold_ms} ms`} set={(v) => update((s) => void (s.hotkeys.hold_threshold_ms = v))} />,
          words: "threshold delay double tap",
        },
        word: {
          name: "Command word",
          when: ({ settings: s }) => s.command.enabled,
          why: ({ settings: s }) => (s.command.trigger_word.trim() ? `Start with it while you dictate, and it becomes a command: “${s.command.trigger_word.trim()}, make this formal.”` : "A word that makes a command of what you dictate. Without one, only the key starts a command."),
          control: () => <Word />,
          words: "trigger wake jarvis",
        },
        backend: isLinux
          ? { name: "How keys are heard", hint: (w) => w.system?.hotkeys.message, control: () => <Backend />, words: "evdev portal wayland off disable" }
          : {
              name: "Listen for keys",
              why: `Without them, the ${trayName} and other apps can still start OpenDictate.`,
              on: ({ settings: s }) => s.hotkeys.backend !== "disabled",
              turn: ({ update }, v) => update((s) => void (s.hotkeys.backend = v ? "auto" : "disabled")),
              words: "off disable shortcuts",
            },
        elsewhere: {
          name: "From other apps",
          fold: true,
          below: ({ settings: s }) => (
            <dl className="codes">
              {[
                ["Dictate", isMac ? "opendictate://toggle" : "opendictate toggle"],
                ["Give a command", isMac ? "opendictate://command" : "opendictate command"],
                ["Record a meeting", isMac ? "opendictate://meeting" : "opendictate meeting"],
                ...s.command.quick_actions.map((a) => [a.name || "Untitled", `${isMac ? "opendictate://action/" : "opendictate action "}${a.id}`]),
              ].map(([name, code]) => (
                <div key={code}>
                  <dt>{name}</dt>
                  <dd>
                    <Code>{code}</Code>
                  </dd>
                </div>
              ))}
            </dl>
          ),
          words: "automation script url raycast shortcuts command line cli quick actions",
        },
      },
    },
  ],
};
