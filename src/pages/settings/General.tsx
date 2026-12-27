import { disable as disableAutostart, enable as enableAutostart, isEnabled as autostartEnabled } from "@tauri-apps/plugin-autostart";
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useState, type ReactNode } from "react";
import { arrows, Pick } from "../../components/controls";
import { Keys, Mic, Tick } from "../../components/icons";
import { Moon, writes } from "../../components/Moon";
import { Button, cx, Link } from "../../components/ui";
import { api, errorText, type Theme } from "../../lib/api";
import { fitModels } from "../../lib/catalog";
import { Cell } from "../../lib/cell";
import { useLocal, useUpdate } from "../../lib/live";
import { quick } from "../../lib/move";
import { isLinux, isMac, trayName } from "../../lib/platform";
import { failed, say } from "../../lib/say";
import { useStore, useUsable } from "../../lib/store";
import { setTheme } from "../../lib/theme";
import { useWorld, type PageOf } from "./parts";

/** A window in small. */
const Mini = ({ look }: { look: "dark" | "light" }) => (
  <span className={cx("mini", look)}>
    <i className="mini-side">
      <i />
      <i />
      <i />
    </i>
    <i className="mini-pane">
      <i />
      <i />
      <i />
    </i>
  </span>
);
const LOOKS: { value: Theme; name: string }[] = [
  { value: "system", name: "Automatic" },
  { value: "light", name: "Light" },
  { value: "dark", name: "Dark" },
];
function Looks() {
  const { settings, update } = useWorld();
  const now = settings.general.theme;
  return (
    <div className="looks" role="radiogroup" aria-label="Appearance" onKeyDown={arrows}>
      {LOOKS.map((l) => (
        <button
          key={l.value}
          type="button"
          role="radio"
          aria-checked={now === l.value}
          tabIndex={now === l.value ? 0 : -1}
          className={cx(now === l.value && "on")}
          onClick={(e) => {
            // It spreads from where it was clicked.
            setTheme(l.value, e.detail ? { x: e.clientX, y: e.clientY } : undefined);
            update((s) => void (s.general.theme = l.value));
          }}
        >
          <span className="shows">
            {l.value !== "light" && <Mini look="dark" />}
            {l.value !== "dark" && <Mini look="light" />}
            {now === l.value && <motion.span layoutId="look" className="picked" transition={quick} />}
          </span>
          {l.name}
        </button>
      ))}
    </div>
  );
}

function AtLogin() {
  const { settings, update } = useWorld();
  const [on, setOn] = useState<boolean | null>(null);
  useEffect(() => void autostartEnabled().then(setOn, () => setOn(false)), []);
  const set = async (v: "hidden" | "window" | "no") => {
    try {
      if (v === "no") await disableAutostart();
      else if (!on) await enableAutostart();
      setOn(v !== "no");
      update((s) => void (s.general.start_hidden = v === "hidden"));
    } catch (e) {
      say(errorText(e), true);
    }
  };
  return (
    <Pick
      label="Open at login"
      disabled={on === null}
      value={!on ? "no" : settings.general.start_hidden ? "hidden" : "window"}
      set={set}
      options={[
        { value: "hidden", name: "In the background" },
        { value: "window", name: "With this window" },
        { value: "no", name: "Don’t open" },
      ]}
    />
  );
}

/** Without an icon there is no other way out. */
function Quits() {
  const { settings } = useWorld();
  return (
    <div className="line-of">
      <span className="says">
        <span className="p">Without the icon, OpenDictate goes on working. To end it:</span>
      </span>
      {/* Save first: a change made a moment ago may still be waiting to be saved. */}
      <Button onClick={() => api.saveSettings(settings).then(() => api.quit()).catch(failed)}>Quit OpenDictate</Button>
    </div>
  );
}

// ---------------------------------------------------------------------------------------------
// What the system allows
// ---------------------------------------------------------------------------------------------

export const Fine = ({ children }: { children: string }) => (
  <span className="fine">
    <Tick size={15} /> {children}
  </span>
);

function MacPermission({ what }: { what: "accessibility" | "microphone" }) {
  const { system, refreshSystem } = useStore();
  const env = system?.environment;
  if (!env) return null;
  const mic = env.microphone;
  if (what === "accessibility" ? env.accessibility : mic === "granted") return <Fine>Allowed</Fine>;
  return (
    <>
      {(what === "accessibility" || mic === "undetermined") && <Button onClick={() => api.requestPermission(what).then(refreshSystem, failed)}>Allow…</Button>}
      {(what === "accessibility" || mic !== "undetermined") && <Button onClick={() => api.openPrivacySettings(what).catch(failed)}>Open System Settings</Button>}
    </>
  );
}

/** Linux: both are allowed with one question. */
function LinuxPermission({ ok }: { ok: boolean }) {
  const { refreshSystem } = useStore();
  const [busy, setBusy] = useState(false);
  if (ok) return <Fine>Allowed</Fine>;
  const fix = async () => {
    setBusy(true);
    try {
      say(await api.fixPermissions(true));
      await refreshSystem();
    } catch (e) {
      failed(e);
    } finally {
      setBusy(false);
    }
  };
  return (
    <Button busy={busy} onClick={fix}>
      Allow…
    </Button>
  );
}

// ---------------------------------------------------------------------------------------------
// This version
// ---------------------------------------------------------------------------------------------

/** What the last "Check for updates" came back with, unless that was an update. */
const answer = new Cell<{ ok: boolean; text: string } | null>(null);

function Version() {
  const { update, setUpdate, installing, install } = useUpdate();
  const [checking, setChecking] = useState(false);
  const found = answer.use();
  useEffect(() => () => answer.set(null), []);
  const check = async () => {
    setChecking(true);
    answer.set(null);
    try {
      const found = await api.checkForUpdates();
      setUpdate(found);
      answer.set(found ? null : { ok: true, text: "You’re up to date" });
    } catch (e) {
      answer.set({ ok: false, text: errorText(e) });
    } finally {
      setChecking(false);
    }
  };
  if (update)
    return (
      <>
        <Button quiet onClick={() => api.openUrl(update.url)}>
          What’s new
        </Button>
        {update.can_install ? (
          <Button primary busy={installing} onClick={install}>
            Update and restart
          </Button>
        ) : (
          <Button primary onClick={() => api.openUrl(update.url)}>
            Download…
          </Button>
        )}
      </>
    );
  const is = checking ? "looks" : found?.ok ? "new" : "idle";
  return (
    <AnimatePresence mode="popLayout" initial={false}>
      <motion.span key={is} className="does" initial={{ opacity: 0, y: 6 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, y: -6, transition: { duration: 0.1 } }} transition={quick}>
        {is === "idle" ? <Button onClick={check}>Check for updates</Button> : is === "looks" ? <Moon size={22} rows={7} goal={writes()} live /> : <Fine>{found!.text}</Fine>}
      </motion.span>
    </AnimatePresence>
  );
}

function AboutVersion() {
  const { update, installing, percent, failure } = useUpdate();
  const found = answer.use();
  const text = (): ReactNode => {
    if (failure) return <span className="wrong">It couldn’t be installed: {failure}</span>;
    if (update) return installing ? `Downloading ${update.version}${percent === null ? "…" : `, ${percent}%`}` : `OpenDictate ${update.version} is available.`;
    if (found && !found.ok) return <span className="wrong">{found.text}</span>;
    return (
      <>
        Free and open source. <Link onClick={() => api.openUrl("https://github.com/burakgon/opendictate-desktop")}>GitHub</Link>
      </>
    );
  };
  return <span aria-live="polite">{text()}</span>;
}

function Reset() {
  const { update } = useStore();
  const usable = useUsable();
  const local = useLocal();
  const reset = async () => {
    const what = "Shortcuts, models, instructions, templates and your words go back to what they were at first. Your keys, meetings and dictations stay.";
    if (!(await api.confirm("Reset all settings?", what, "Reset"))) return;
    try {
      await api.resetSettings();
      update((s) => fitModels(s, usable, local));
      say("Everything is as it was at first");
    } catch (e) {
      failed(e);
    }
  };
  return (
    <Button quiet className="reset" onClick={reset}>
      Reset all settings…
    </Button>
  );
}

const glyph = (icon: ReactNode) => <span className="glyph">{icon}</span>;

export const General: PageOf = {
  tab: "general",
  cards: [
    { title: "Appearance", rows: { theme: { title: "Appearance", below: () => <Looks />, words: "theme dark light mode night day automatic system" } } },
    {
      rows: {
        login: { name: "Open at login", control: () => <AtLogin />, words: "autostart startup boot minimized background hidden" },
        tray: {
          name: `Show in the ${trayName}`,
          hint: ({ settings: s }) => (s.general.show_tray_icon ? "The icon turns red while you’re recording." : `To get back to this window, ${isMac ? "open OpenDictate from Spotlight or the Finder" : "start OpenDictate again"}. While a meeting is recorded, the icon is there anyway.`),
          on: ({ settings: s }) => s.general.show_tray_icon,
          turn: ({ update }, v) => update((s) => void (s.general.show_tray_icon = v)),
          below: ({ settings: s }) => !isMac && !s.general.show_tray_icon && <Quits />,
          words: "menu bar tray icon quit",
        },
      },
    },
    {
      title: "Permissions",
      note: ({ system }) => (isLinux && system ? `Session: ${system.environment.session_type || "unknown"}, ${system.environment.desktop || "unknown desktop"}${system.environment.layer_shell ? ", with layer-shell" : ""}.` : undefined),
      rows: {
        hearing: {
          name: isMac ? "Microphone" : "Shortcuts with a single key",
          before: glyph(isMac ? <Mic /> : <Keys />),
          when: () => isMac || isLinux,
          hint: ({ system }) => (isLinux ? "Such as Right Ctrl. Through /dev/input." : system?.environment.microphone === "undetermined" ? "macOS asks the first time you speak." : "So it can hear you."),
          control: ({ system }) => (isMac ? <MacPermission what="microphone" /> : system && <LinuxPermission ok={system.environment.input_access} />),
          words: "permission privacy input group",
        },
        typing: {
          name: "Typing in other apps",
          before: glyph(<Keys />),
          when: () => isMac || isLinux,
          hint: ({ system }) => {
            if (isLinux && system && !system.environment.uinput_access) return "Through /dev/uinput, which OpenDictate may not use yet.";
            if (isLinux) return (!system?.injection_ok && system?.injection_error) || "So your words appear where your cursor is.";
            return system?.environment.accessibility
              ? "So your words appear where your cursor is."
              : "Under Accessibility. If it is switched on and still doesn’t work, macOS has kept an old entry: remove OpenDictate from the list with the minus button, and allow it again.";
          },
          control: ({ system }) => (isMac ? <MacPermission what="accessibility" /> : system && <LinuxPermission ok={system.environment.uinput_access && system.injection_ok} />),
          words: "permission accessibility uinput",
        },
      },
    },
    {
      rows: {
        updates: { name: ({ system }) => `OpenDictate ${system?.version ?? ""}`, hint: <AboutVersion />, control: () => <Version />, words: "version update licence github about" },
        daily: {
          name: "Check for updates automatically",
          on: ({ settings: s }) => s.general.check_updates,
          turn: ({ update }, v) => update((s) => void (s.general.check_updates = v)),
          words: "version update daily",
        },
      },
    },
    { bare: true, rows: { reset: { title: "Reset all settings", below: () => <Reset />, words: "reset defaults start over" } } },
  ],
};
