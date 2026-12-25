import { disable as disableAutostart, enable as enableAutostart, isEnabled as autostartEnabled } from "@tauri-apps/plugin-autostart";
import { openUrl } from "@tauri-apps/plugin-opener";
import { useEffect, useState, type ReactNode } from "react";
import { Tick } from "../../components/icons";
import { Button, Link, Seg, Toggle, useSay } from "../../components/ui";
import { api, errorText, type Theme } from "../../lib/api";
import { fitModels } from "../../lib/catalog";
import { Cell, useCell, useLocal, useUpdate } from "../../lib/live";
import { isLinux, isMac, trayName } from "../../lib/platform";
import { useStore, useUsable } from "../../lib/store";
import { useWorld, type PageOf } from "./parts";

function AtLogin() {
  const say = useSay();
  const [on, setOn] = useState(false);
  useEffect(() => void autostartEnabled().then(setOn, () => {}), []);
  const set = (v: boolean) =>
    (v ? enableAutostart() : disableAutostart()).then(
      () => setOn(v),
      (e) => say(errorText(e), true),
    );
  return <Toggle label="Open at login" checked={on} onChange={set} />;
}

function Tray() {
  const { settings, update } = useWorld();
  const say = useSay();
  const on = settings.general.show_tray_icon;
  return (
    <>
      {!isMac && !on && (
        // Save first: a change made a moment ago may still be waiting to be saved.
        <Button onClick={() => api.saveSettings(settings).then(() => api.quit()).catch((e) => say(errorText(e), true))}>Quit OpenDictate</Button>
      )}
      <Toggle label="Show an icon" checked={on} onChange={(v) => update((s) => void (s.general.show_tray_icon = v))} />
    </>
  );
}

// ---------------------------------------------------------------------------------------------
// What the system allows
// ---------------------------------------------------------------------------------------------

const Allowed = () => (
  <span className="fine">
    <Tick />
    Allowed
  </span>
);

function MacPermission({ what }: { what: "accessibility" | "microphone" }) {
  const { system, refreshSystem } = useStore();
  const say = useSay();
  const env = system?.environment;
  if (!env) return null;
  const mic = env.microphone;
  if (what === "accessibility" ? env.accessibility : mic === "granted") return <Allowed />;
  const failed = (e: unknown) => say(errorText(e), true);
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
  const say = useSay();
  const [busy, setBusy] = useState(false);
  if (ok) return <Allowed />;
  const fix = async () => {
    setBusy(true);
    try {
      say(await api.fixPermissions(true));
      await refreshSystem();
    } catch (e) {
      say(errorText(e), true);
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
  useEffect(() => () => answer.set(null), []);
  const check = async () => {
    setChecking(true);
    answer.set(null);
    try {
      const found = await api.checkForUpdates();
      setUpdate(found);
      answer.set(found ? null : { ok: true, text: "This is the latest version." });
    } catch (e) {
      answer.set({ ok: false, text: errorText(e) });
    } finally {
      setChecking(false);
    }
  };
  if (!update)
    return (
      <Button busy={checking} onClick={check}>
        Check for updates
      </Button>
    );
  return (
    <>
      <Button onClick={() => openUrl(update.url)}>What’s new</Button>
      {update.can_install ? (
        <Button primary busy={installing} onClick={install}>
          Update and restart
        </Button>
      ) : (
        <Button primary onClick={() => openUrl(update.url)}>
          Download…
        </Button>
      )}
    </>
  );
}

function AboutVersion() {
  const { update, installing, percent, failure } = useUpdate();
  const found = useCell(answer, (a) => a);
  const text = (): ReactNode => {
    if (failure) return <span className="rec">It could not be installed: {failure}</span>;
    if (update) return installing ? `Downloading ${update.version}${percent === null ? "…" : `, ${percent}%`}` : `OpenDictate ${update.version} is available.`;
    if (found) return <span className={found.ok ? undefined : "rec"}>{found.text}</span>;
    return (
      <>
        Free and open source, under the MIT licence. <Link onClick={() => openUrl("https://github.com/burakgon/opendictate-desktop")}>GitHub</Link>
      </>
    );
  };
  return <span aria-live="polite">{text()}</span>;
}

function Reset() {
  const { update } = useStore();
  const usable = useUsable();
  const local = useLocal();
  const say = useSay();
  const reset = async () => {
    const what = "Shortcuts, models, instructions, templates and your vocabulary go back to what they were at first. Your keys, meetings and dictations stay.";
    if (!(await api.confirm("Reset all settings?", what, "Reset"))) return;
    try {
      await api.resetSettings();
      update((s) => fitModels(s, usable, local));
      say("Everything is as it was at first");
    } catch (e) {
      say(errorText(e), true);
    }
  };
  return <Button onClick={reset}>Reset all settings…</Button>;
}

export const General: PageOf = {
  tab: "general",
  name: "General",
  state: ({ system }) => (system ? `Version ${system.version}` : ""),
  cards: [
    {
      rows: {
        theme: {
          name: "Appearance",
          control: ({ settings: s, update }) => (
            <Seg<Theme>
              label="Appearance"
              value={s.general.theme}
              onChange={(v) => update((s) => void (s.general.theme = v))}
              options={[
                { value: "system", label: "As in the system" },
                { value: "light", label: "Light" },
                { value: "dark", label: "Dark" },
              ]}
            />
          ),
          words: "theme dark light mode",
        },
        login: { name: "Open OpenDictate when I log in", control: () => <AtLogin />, words: "autostart startup boot" },
        hidden: {
          name: "Start without this window",
          control: ({ settings: s, update }) => <Toggle label="Start without this window" checked={s.general.start_hidden} onChange={(v) => update((s) => void (s.general.start_hidden = v))} />,
          words: "minimized background",
        },
        tray: {
          name: `Show an icon in the ${trayName}`,
          hint: ({ settings: s }) =>
            s.general.show_tray_icon ? undefined : `${isMac ? "Open OpenDictate again from Spotlight or the Finder" : "Start OpenDictate again"} to get back to this window. While a meeting is recorded, the icon is there in any case.`,
          control: () => <Tray />,
          words: "menu bar tray icon",
        },
      },
    },
    {
      title: isMac ? "What macOS allows" : "What the system allows",
      hint: ({ system }) => (isLinux && system ? `Session: ${system.environment.session_type || "unknown"}, ${system.environment.desktop || "unknown desktop"}${system.environment.layer_shell ? ", with layer-shell" : ""}.` : undefined),
      rows: {
        typing: {
          name: "Typing into other apps",
          when: () => isMac || isLinux,
          hint: ({ system }) => {
            if (isLinux && system && !system.environment.uinput_access) return "Through /dev/uinput, which OpenDictate may not use yet.";
            if (isLinux) return (!system?.injection_ok && system?.injection_error) || "Through /dev/uinput.";
            return system?.environment.accessibility
              ? "Under Accessibility. Also for shortcuts with a single key."
              : "Under Accessibility. Also to read the selected text, and for shortcuts with a single key. If it is switched on and still doesn’t work, macOS has kept an old entry: remove OpenDictate from the list with the minus button, and allow it again.";
          },
          control: ({ system }) => (isMac ? <MacPermission what="accessibility" /> : system && <LinuxPermission ok={system.environment.uinput_access && system.injection_ok} />),
          words: "permission accessibility uinput",
        },
        hearing: {
          name: isMac ? "The microphone" : "Shortcuts with a single key",
          when: () => isMac || isLinux,
          hint: ({ system }) => (isLinux ? "Such as Right Ctrl. Through /dev/input." : system?.environment.microphone === "undetermined" ? "macOS asks the first time you speak." : undefined),
          control: ({ system }) => (isMac ? <MacPermission what="microphone" /> : system && <LinuxPermission ok={system.environment.input_access} />),
          words: "permission privacy input group",
        },
      },
    },
    {
      title: "This version",
      rows: {
        updates: { name: ({ system }) => `OpenDictate ${system?.version ?? ""}`, hint: <AboutVersion />, control: () => <Version />, words: "version update licence github about" },
        daily: {
          name: "Look for a new version once a day",
          control: ({ settings: s, update }) => <Toggle label="Look for updates" checked={s.general.check_updates} onChange={(v) => update((s) => void (s.general.check_updates = v))} />,
          words: "version update automatic",
        },
        reset: { name: "Start over", hint: "Your keys and everything you have recorded stay.", control: () => <Reset />, words: "reset defaults" },
      },
    },
  ],
};
