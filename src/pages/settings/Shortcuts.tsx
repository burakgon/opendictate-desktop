import type { ReactNode } from "react";
import { HotkeyRecorder, stopTaking, useTaking } from "../../components/HotkeyRecorder";
import { Button, Cap, cx, Notice, Pick, Slide, Toggle, useSay, type Options } from "../../components/ui";
import { api, errorText, type HotkeyBackend, type HotkeyMode, type Settings } from "../../lib/api";
import { isCopilotKey, isModifier, neededForWriting, prettyToken, sameAccelerator, splitAccelerator, usesFnKey } from "../../lib/keys";
import { isLinux, isMac, os, trayName, type Os } from "../../lib/platform";
import { useStore } from "../../lib/store";
import { Code, useWorld, type PageOf, type World } from "./parts";

const MODES: { value: HotkeyMode; label: string }[] = [
  { value: "hybrid", label: "Tap, or hold while you speak" },
  { value: "toggle", label: "Tap to start and stop" },
  { value: "hold", label: "Hold while you speak" },
];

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

/** How a command is given: with the same key, with one of its own (and how that works), or not at all. */
type How = "same" | HotkeyMode | "off";
function Command() {
  const { settings, update, os } = useWorld();
  const { hotkeys: h, command: c } = settings;
  const how: How = !c.enabled ? "off" : shares(settings) ? "same" : h.command_mode;
  const options: Options<How> = [
    { value: "same", label: isCopilotKey(h.dictate) ? "Double-tap the same key" : "Hold the same key", note: "A tap dictates" },
    "A shortcut of its own",
    ...MODES,
    "",
    { value: "off", label: "No commands" },
  ];
  const choose = (v: How) =>
    update((s) => {
      s.command.enabled = v !== "off";
      if (v === "off") return;
      if (v === "same") return void (s.hotkeys.command = s.hotkeys.dictate);
      s.hotkeys.command_mode = v;
      if (!sameAccelerator(s.hotkeys.dictate, s.hotkeys.command)) return;
      const some = ["Ctrl+Alt+Space", "Ctrl+Alt+Shift+Space"];
      if (!isMac && !isLinux) some.reverse();
      const taken = (k: string) => [s.hotkeys.dictate, s.hotkeys.meeting].some((used) => sameAccelerator(used, k));
      s.hotkeys.command = [...some, "Ctrl+Alt+Shift+C"].find((k) => !taken(k))!;
    });
  return (
    <>
      {how !== "off" && how !== "same" && <HotkeyRecorder name="command" value={h.command} os={os} onChange={(v) => update((s) => void (s.hotkeys.command = v))} />}
      <Pick label="How to give a command" value={how} onChange={choose} options={options} />
    </>
  );
}

// ---------------------------------------------------------------------------------------------
// The corner of the keyboard where the key is
// ---------------------------------------------------------------------------------------------

/** What it is, its sign, the word on it, and how wide it is. */
type Key = [token: string, sign: ReactNode, word: string, width: number];
const Globe = () => (
  <svg width="15" height="15" viewBox="0 0 15 15" fill="none" stroke="currentColor" strokeWidth="1.2">
    <circle cx="7.5" cy="7.5" r="6.2" />
    <ellipse cx="7.5" cy="7.5" rx="2.8" ry="6.2" />
    <path d="M1.3 7.5h12.4" />
  </svg>
);
const Lines = () => (
  <svg width="14" height="14" viewBox="0 0 14 14" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round">
    <path d="M2 3.2h10M2 7h10M2 10.8h10" />
  </svg>
);
const RIGHT: Key[] = [["Space", "", "", 1.1], ["RightAlt", "AltGr", "", 1.14], ["Menu", <Lines />, "", 0.86], ["RightCtrl", "Ctrl", "", 1.2]];
const LEFT: Key[] = [["Ctrl", "Ctrl", "", 1.12], ["Super", isLinux ? "Super" : "Win", "", 1], ["Alt", "Alt", "", 1], ["Space", "Space", "", 2.6]];
const BOARDS: Record<Os, { side: "left" | "right"; keys: Key[] }[]> = {
  mac: [
    { side: "right", keys: [["Space", "", "", 1.3], ["RightSuper", "⌘", "command", 1.62], ["RightAlt", "⌥", "option", 1.24]] },
    { side: "left", keys: [["Fn", <Globe />, "fn", 1], ["Ctrl", "⌃", "control", 1.1], ["Alt", "⌥", "option", 1.1], ["Super", "⌘", "command", 1.5], ["Space", "", "", 1.6]] },
  ],
  linux: [{ side: "right", keys: RIGHT }, { side: "left", keys: LEFT }],
  windows: [{ side: "left", keys: LEFT }, { side: "right", keys: RIGHT }],
};

const Arrow = ({ turn }: { turn: number }) => (
  <svg width="9" height="9" viewBox="0 0 9 9" fill="currentColor" style={{ transform: `rotate(${turn}deg)` }}>
    <path d="M4.5 1.6 8 7.4H1z" />
  </svg>
);

function Board({ accel, open, choose }: { accel: string; open: boolean; choose: (accel: string) => void }) {
  const now = splitAccelerator(accel);
  const is = (key: string, token: string) => key === token || `Left${key}` === token;
  // While a key is waited for, those that are best on their own are offered.
  const known = open ? BOARDS[os][0] : BOARDS[os].find((b) => now.every((t) => b.keys.some((k) => is(k[0], t))));
  const keys: Key[] = known?.keys ?? now.map((t) => [t, prettyToken(t, isMac ? "macos" : os), "", t.length > 2 ? 1.4 : 1]);
  const arrows = known?.side === "right";
  return (
    <div className={cx("board", known?.side ?? "free")} style={{ gridTemplateColumns: keys.map((k) => `${k[3]}fr`).join(" ") + (arrows ? " 0.8fr 0.8fr 0.8fr" : "") }}>
      {keys.map(([token, sign, word]) => {
        const inner = (
          <>
            <span>{sign}</span>
            {word && <small>{word}</small>}
          </>
        );
        if (open && token.startsWith("Right") && !neededForWriting(token))
          return (
            <button key={token} type="button" className="kbd can" aria-label={`Use ${prettyToken(token, isMac ? "macos" : os)}`} onClick={() => choose(token)}>
              {inner}
            </button>
          );
        return (
          <kbd key={token} className={cx(token === "Space" && arrows && "space", !open && now.some((t) => is(token, t)) && "on")}>
            {inner}
          </kbd>
        );
      })}
      {arrows && (
        <>
          <kbd className="arrow">
            <Arrow turn={-90} />
          </kbd>
          <kbd className="arrow two">
            <i>
              <Arrow turn={0} />
            </i>
            <i>
              <Arrow turn={180} />
            </i>
          </kbd>
          <kbd className="arrow">
            <Arrow turn={90} />
          </kbd>
        </>
      )}
    </div>
  );
}

function Picture() {
  const { settings, update } = useStore();
  const open = useTaking() === "dictate";
  const h = settings.hotkeys;
  const both = shares(settings);
  const many = splitAccelerator(h.dictate).length > 1 && !isCopilotKey(h.dictate);
  const [tap, it] = many ? ["Press them", "them"] : ["Tap it", "it"];
  const does: [string, string][] = [];
  if (both || h.dictate_mode !== "hold") does.push([tap, `and speak. ${tap} again, and your words are typed where the cursor is.`]);
  if (both) does.push([isCopilotKey(h.dictate) ? "Double-tap it" : `Hold ${it}`, "and say what should happen to the text you have selected."]);
  else if (h.dictate_mode !== "toggle") does.push([`Hold ${it}`, "while you speak, and your words are typed when you let go."]);
  if (open) does.splice(0, 2, ["Press the key you want", os === "windows" ? "together with Ctrl or Alt, so that it isn’t needed for writing." : "or click it here. A key on its own is best: you find it without looking."]);
  return (
    <div className="hero">
      <Board
        accel={h.dictate}
        open={open}
        choose={(accel) => {
          stopTaking();
          update(setDictate(accel));
        }}
      />
      <dl>
        {does.map(([a, b]) => (
          <div key={a}>
            <dt>{a}</dt> <dd>{b}</dd>
          </div>
        ))}
      </dl>
    </div>
  );
}

/** What keeps the shortcuts from working. */
function Notices() {
  const { settings, system } = useWorld();
  const say = useSay();
  const now = system?.hotkeys;
  const h = settings.hotkeys;
  const all = [h.dictate, settings.command.enabled ? h.command : "", h.meeting].filter(Boolean);
  const alone = (accel: string) => {
    const parts = splitAccelerator(accel);
    return parts.length > 0 && parts.every(isModifier);
  };
  const desktop = <Button onClick={() => api.openShortcutSettings().catch((e) => say(errorText(e), true))}>Open the desktop’s settings</Button>;
  return (
    <>
      {now && !now.ok && (
        <Notice title="The shortcuts don’t work" action={now.backend === "portal" && desktop}>
          {now.message}
        </Notice>
      )}
      {now?.backend === "portal" && all.some(alone) && (
        <Notice title="Your desktop can’t use a key on its own">
          Choose a combination such as Ctrl+Alt+Space, or allow OpenDictate to read the keyboard, under General.
        </Notice>
      )}
      {isMac && all.some(usesFnKey) && <Notice title="macOS uses the fn key, too">Set System Settings → Keyboard → “Press 🌐 key to” to “Do Nothing”.</Notice>}
    </>
  );
}

function Backend() {
  const { settings, update, system } = useWorld();
  const say = useSay();
  const value = settings.hotkeys.backend;
  const set = (v: HotkeyBackend) => update((s) => void (s.hotkeys.backend = v));
  if (!isLinux) return <Toggle label="Listen for shortcuts" checked={value !== "disabled"} onChange={(on) => set(on ? "auto" : "disabled")} />;
  return (
    <>
      {system?.hotkeys.backend === "portal" && <Button onClick={() => api.openShortcutSettings().catch((e) => say(errorText(e), true))}>Open the desktop’s settings</Button>}
      <Pick
        label="How keys are heard"
        value={value}
        onChange={set}
        options={[
          { value: "auto", label: "In the best way available" },
          { value: "evdev", label: "By reading the keyboard" },
          { value: "portal", label: "Through the desktop" },
          { value: "disabled", label: "Not at all" },
        ]}
      />
    </>
  );
}

const nameOf = (accel: string, w: World) => {
  const parts = splitAccelerator(accel).map((t) => prettyToken(t, w.os));
  return parts.length > 1 && !isMac ? parts.join("+") : parts.join(parts.length > 1 ? "" : " ");
};

export const Shortcuts: PageOf = {
  tab: "shortcuts",
  name: "Shortcuts",
  state: (w) => nameOf(w.settings.hotkeys.dictate, w),
  picture: () => <Picture />,
  notices: () => <Notices />,
  cards: [
    {
      rows: {
        dictate: {
          name: "Dictate",
          hint: "Your words are typed where the cursor is.",
          control: ({ settings: s, update, os }) => (
            <>
              <HotkeyRecorder name="dictate" value={s.hotkeys.dictate} os={os} onChange={(v) => update(setDictate(v))} />
              {!shares(s) && <Pick label="How the shortcut works" value={s.hotkeys.dictate_mode} onChange={(v) => update((s) => void (s.hotkeys.dictate_mode = v))} options={MODES} />}
            </>
          ),
          words: "hotkey shortcut key tap hold push to talk",
        },
        command: {
          name: "Give a command",
          hint: (w) => (w.settings.command.enabled ? "Say what should happen to the text you have selected." : "Nothing listens for commands."),
          control: () => <Command />,
          words: "hotkey shortcut voice command off",
        },
        meeting: {
          name: "Record a meeting",
          hint: "Starts a recording like the last one, and ends it.",
          control: ({ settings: s, update, os }) => <HotkeyRecorder allowNone name="meeting" value={s.hotkeys.meeting} os={os} onChange={(v) => update((s) => void (s.hotkeys.meeting = v))} />,
          words: "hotkey shortcut call",
        },
        escape: {
          name: "Throw a recording away",
          hint: "While you speak.",
          control: ({ settings: s, update }) => (
            <>
              <span className="caps">
                <Cap name={isMac ? "esc" : "Esc"} />
              </span>
              <Toggle label="Escape throws the recording away" checked={s.hotkeys.escape_cancels} onChange={(v) => update((s) => void (s.hotkeys.escape_cancels = v))} />
            </>
          ),
          words: "escape cancel",
        },
      },
    },
  ],
  rare: {
    held: {
      name: "Held counts after",
      hint: "A shorter press is a tap.",
      when: ({ settings: s }) => shares(s) || s.hotkeys.dictate_mode === "hybrid" || (s.command.enabled && s.hotkeys.command_mode === "hybrid"),
      control: ({ settings: s, update }) => (
        <Slide label="Held counts after" value={s.hotkeys.hold_threshold_ms} min={200} max={800} step={25} shown={`${s.hotkeys.hold_threshold_ms} ms`} onChange={(v) => update((s) => void (s.hotkeys.hold_threshold_ms = v))} />
      ),
      words: "threshold delay double tap",
    },
    backend: {
      name: isLinux ? "How keys are heard" : "Listen for shortcuts",
      hint: (w) => (isLinux ? w.system?.hotkeys.message : `Without them, the ${trayName} and other apps can still start OpenDictate.`),
      control: () => <Backend />,
      words: "evdev portal wayland off disable",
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
};
