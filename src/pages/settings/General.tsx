import { motion } from "motion/react";
import { useEffect, useRef, useState } from "react";
import { arrows, Slide } from "../../components/controls";
import { Tick } from "../../components/icons";
import { Button, cx } from "../../components/ui";
import { api, type OverlayPosition, type Theme } from "../../lib/api";
import { fitModels } from "../../lib/catalog";
import { askAtLogin, atLogin, useLocal } from "../../lib/live";
import { quick } from "../../lib/move";
import { isLinux, isMac, trayName } from "../../lib/platform";
import { failed, say } from "../../lib/say";
import { useStore, useUsable } from "../../lib/store";
import { setTheme } from "../../lib/theme";
import { Unfolds, useWorld, type PageOf, type World } from "./parts";
import { Work } from "./Work";

/** A window in small. */
const Mini = ({ look }: { look: "dark" | "light" }) => (
  <span className={cx("mini", look)}>
    <i className="mini-win">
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
    <Button onClick={reset}>Reset…</Button>
  );
}

/** What the system allows, in one line. What is missing is listed. */
function Permissions() {
  const { system } = useWorld();
  const env = system?.environment;
  if (!env) return null;
  const all = isMac
    ? [
        { id: "microphone", name: "Microphone", ok: env.microphone === "granted", hint: env.microphone === "undetermined" ? "macOS asks the first time you speak." : "So it can hear you.", does: <MacPermission what="microphone" /> },
        {
          id: "typing",
          name: "Typing in other apps",
          ok: env.accessibility,
          hint: "Under Accessibility. If it is switched on and still doesn’t work, macOS has kept an old entry: remove OpenDictate from the list with the minus button, and allow it again.",
          does: <MacPermission what="accessibility" />,
        },
      ]
    : [
        { id: "keys", name: "Shortcuts with a single key", ok: env.input_access, hint: "Such as Right Ctrl.", does: <LinuxPermission ok={env.input_access} /> },
        { id: "typing", name: "Typing in other apps", ok: env.uinput_access && !!system.injection_ok, hint: (!system.injection_ok && system.injection_error) || "So your words appear where your cursor is.", does: <LinuxPermission ok={env.uinput_access && !!system.injection_ok} /> },
      ];
  const missing = all.filter((p) => !p.ok);
  return (
    <>
      <div className="line-of">
        <span className="says">
          <b>Permissions</b>
        </span>
        <div className="does">{missing.length ? <span className="wrong">{missing.length === 1 ? "One is missing" : `${missing.length} are missing`}</span> : <Fine>All allowed</Fine>}</div>
      </div>
      <Unfolds open={missing.length > 0}>
        <div className="missing">
          {missing.map((p) => (
            <div key={p.id} className="line-of">
              <span className="says">
                <b>{p.name}</b>
                <span className="p">{p.hint}</span>
              </span>
              <div className="does">{p.does}</div>
            </div>
          ))}
        </div>
      </Unfolds>
    </>
  );
}

/** Whether it opens by itself is known to the system, not to the settings. */
function useAtLogin() {
  const on = atLogin.use();
  useEffect(() => {
    askAtLogin();
    addEventListener("focus", askAtLogin);
    return () => removeEventListener("focus", askAtLogin);
  }, []);
  return on;
}
function AtLogin() {
  const on = useAtLogin();
  const set = (v: boolean) => {
    atLogin.set(v);
    api.setAtLogin(v).catch((e) => {
      atLogin.set(!v);
      failed(e);
    });
  };
  return (
    <button type="button" role="switch" aria-checked={!!on} disabled={on === null} className="line-of turn" onClick={() => set(!on)}>
      <span className="says">
        <b>Open at login</b>
      </span>
      <span className={cx("switch", on && "on")}>
        <i />
      </span>
    </button>
  );
}

// ---------------------------------------------------------------------------------------------
// While somebody speaks
// ---------------------------------------------------------------------------------------------

const overlay = (w: World) => w.system?.environment.overlay_available ?? true;
const strip = (w: World): OverlayPosition | "no" => (w.settings.general.show_overlay && overlay(w) ? w.settings.general.overlay_position : "no");
const PLACES: { value: OverlayPosition | "no"; name: string }[] = [
  { value: "bottom", name: "At the bottom" },
  { value: "top", name: "At the top" },
  { value: "no", name: "Hidden" },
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


export const General: PageOf = {
  tab: "general",
  cards: [
    { rows: { work: { below: () => <Work /> } } },
    { title: "Appearance", rows: { theme: { title: "Appearance", below: () => <Looks />, words: "theme dark light mode night day automatic system" } } },
    {
      title: "While you dictate",
      rows: {
        strip: { title: "Where the moon appears", below: () => <Places />, words: "overlay strip position window top bottom pop-up moon" },
        sounds: { name: "Sounds", control: () => <Sounds />, words: "volume beep quiet mute" },
      },
    },
    {
      rows: {
        login: { title: "Open at login", below: () => <AtLogin />, words: "autostart startup boot background" },
        tray: {
          name: `Show in the ${trayName}`,
          hint: ({ settings: s }) => !s.general.show_tray_icon && `To get back to this window, ${isMac ? "open OpenDictate from Spotlight or the Finder" : "start OpenDictate again"}. While a meeting is recorded, the icon is there anyway.`,
          on: ({ settings: s }) => s.general.show_tray_icon,
          turn: ({ update }, v) => update((s) => void (s.general.show_tray_icon = v)),
          below: ({ settings: s }) => !isMac && !s.general.show_tray_icon && <Quits />,
          words: "menu bar tray icon quit",
        },
        permissions: { title: "Permissions", when: () => isMac || isLinux, below: () => <Permissions />, words: "permission privacy accessibility microphone input group uinput typing" },
      },
    },
  ],
  rare: [
    {
      rows: {
        hidden: {
          name: "Start without a window",
          why: "Open OpenDictate a second time to see it.",
          on: ({ settings: s }) => s.general.start_hidden,
          turn: ({ update }, v) => update((s) => void (s.general.start_hidden = v)),
          words: "minimized background hidden",
        },
        reset: { name: "Reset all settings", control: () => <Reset />, words: "reset defaults start over" },
      },
    },
  ],
};
