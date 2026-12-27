import { motion } from "motion/react";
import { useEffect, useState, type ReactNode } from "react";
import { arrows, Toggle } from "../../components/controls";
import { Keys, Mic, Tick } from "../../components/icons";
import { Button, cx } from "../../components/ui";
import { api, type Theme } from "../../lib/api";
import { fitModels } from "../../lib/catalog";
import { useLocal } from "../../lib/live";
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

/** The system knows that, not the settings. */
function AtLogin() {
  const [on, setOn] = useState<boolean | null>(null);
  useEffect(() => {
    const ask = () => void api.atLogin().then(setOn, () => setOn(false));
    ask();
    // It can be changed there too.
    addEventListener("focus", ask);
    return () => removeEventListener("focus", ask);
  }, []);
  const set = (v: boolean) => {
    setOn(v);
    api.setAtLogin(v).catch((e) => {
      setOn(!v);
      failed(e);
    });
  };
  return <Toggle name="Open at login" hint="In the background, ready for you to speak." on={!!on} disabled={on === null} set={set} />;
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
        login: { title: "Open at login", below: () => <AtLogin />, words: "autostart startup boot background" },
        hidden: {
          name: "Start without this window",
          hint: "Open OpenDictate a second time to see it.",
          on: ({ settings: s }) => s.general.start_hidden,
          turn: ({ update }, v) => update((s) => void (s.general.start_hidden = v)),
          words: "minimized background hidden",
        },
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
      rows: {
        hearing: {
          name: isMac ? "Microphone" : "Shortcuts with a single key",
          before: glyph(isMac ? <Mic /> : <Keys />),
          when: () => isMac || isLinux,
          hint: ({ system }) => (isLinux ? "Such as Right Ctrl." : system?.environment.microphone === "undetermined" ? "macOS asks the first time you speak." : "So it can hear you."),
          control: ({ system }) => (isMac ? <MacPermission what="microphone" /> : system && <LinuxPermission ok={system.environment.input_access} />),
          words: "permission privacy input group",
        },
        typing: {
          name: "Typing in other apps",
          before: glyph(<Keys />),
          when: () => isMac || isLinux,
          hint: ({ system }) => {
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
    { bare: true, rows: { reset: { title: "Reset all settings", below: () => <Reset />, words: "reset defaults start over" } } },
  ],
};
