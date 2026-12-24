import { disable as disableAutostart, enable as enableAutostart, isEnabled as autostartEnabled } from "@tauri-apps/plugin-autostart";
import { openUrl } from "@tauri-apps/plugin-opener";
import { useEffect, useState } from "react";
import { useUpdate } from "../../components/Issues";
import { Button, Check, Heading, Link, Notice, Select, Setting, useSay } from "../../components/ui";
import { api, errorText, type HotkeyBackend, type OverlayPosition, type Theme } from "../../lib/api";
import { fitModels } from "../../lib/catalog";
import { isModifier, splitAccelerator, usesFnKey } from "../../lib/keys";
import { isMac, trayName } from "../../lib/platform";
import { useStore, useUsable } from "../../lib/store";

/** Whether something is allowed, and how to change that. */
function Permission({ ok, text, missing, ask, open }: { ok: boolean; text: string; missing: string; ask?: () => void; open?: () => void }) {
  return (
    <div className="flex w-full flex-wrap items-center gap-x-3 gap-y-1">
      <span className={ok ? "" : "text-amber"}>{ok ? text : missing}</span>
      {!ok && ask && <Button onClick={ask}>Allow…</Button>}
      {!ok && open && <Link onClick={open}>Open System Settings</Link>}
    </div>
  );
}

function MacPermissions() {
  const { system, refreshSystem } = useStore();
  const say = useSay();
  const env = system?.environment;
  if (!env) return null;
  const failed = (e: unknown) => say(errorText(e), true);
  const ask = (kind: "accessibility" | "microphone") => api.requestPermission(kind).then(refreshSystem, failed);
  const mic = env.microphone;
  return (
    <>
      <Setting
        name="Typing"
        hint={
          env.accessibility
            ? undefined
            : "Needed to type into other apps, to read the selected text, and for shortcuts with a single key such as Right ⌘. If it is switched on already and still doesn’t work, macOS has kept an old entry: remove OpenDictate from the list with the minus button and allow it again."
        }
      >
        <Permission
          ok={env.accessibility}
          text="Allowed under Accessibility"
          missing="Not allowed yet"
          ask={() => ask("accessibility")}
          open={() => api.openPrivacySettings("accessibility").catch(failed)}
        />
      </Setting>
      <Setting name="Microphone">
        <Permission
          ok={mic === "granted"}
          text="Allowed"
          missing={mic === "undetermined" ? "macOS asks the first time you speak" : "Not allowed"}
          ask={mic === "undetermined" ? () => ask("microphone") : undefined}
          open={mic === "undetermined" ? undefined : () => api.openPrivacySettings("microphone").catch(failed)}
        />
      </Setting>
    </>
  );
}

function LinuxPermissions() {
  const { system, refreshSystem } = useStore();
  const say = useSay();
  const [busy, setBusy] = useState(false);
  const env = system?.environment;
  if (!system || !env) return null;
  const typing = env.uinput_access && system.injection_ok;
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
    <Setting
      name="Permissions"
      hint={
        <>
          Session: {env.session_type || "unknown"}, {env.desktop || "unknown desktop"}. {env.layer_shell ? "The overlay uses layer-shell." : ""}
        </>
      }
    >
      <div>
        <div className={typing ? "" : "text-amber"}>{typing ? "OpenDictate can type into other apps" : "OpenDictate can’t type into other apps yet (/dev/uinput)"}</div>
        <div className={env.input_access ? "" : "text-ink-2"}>{env.input_access ? "Single keys such as Right Ctrl work as shortcuts" : "Single keys such as Right Ctrl don’t work as shortcuts (/dev/input)"}</div>
        {(!typing || !env.input_access) && (
          <Button className="mt-2" busy={busy} onClick={fix}>
            Allow both…
          </Button>
        )}
      </div>
    </Setting>
  );
}

function Shortcuts() {
  const { settings, update, system } = useStore();
  const say = useSay();
  const os = system?.environment.os;
  const hk = settings.hotkeys;
  const now = system?.hotkeys;
  const lone = (accel: string) => {
    const parts = splitAccelerator(accel);
    return parts.length > 0 && parts.every(isModifier);
  };
  const all = [hk.dictate, hk.command, hk.meeting].filter(Boolean);
  const options: { value: HotkeyBackend; label: string }[] =
    os === "linux"
      ? [
          { value: "auto", label: "On, in the best way available" },
          { value: "evdev", label: "On, reading the keyboard directly" },
          { value: "portal", label: "On, through the desktop" },
          { value: "disabled", label: "Off" },
        ]
      : [
          { value: "auto", label: "On" },
          { value: "disabled", label: "Off" },
        ];
  const code = (text: string) => <code className="selectable font-mono text-ink">{text}</code>;
  return (
    <>
      <Setting name="Shortcuts" hint={now && (!now.ok || os === "linux") ? <span className={now.ok ? "" : "text-amber"}>{now.message}</span> : undefined}>
        <Select<HotkeyBackend> label="Shortcuts" className="w-72" value={hk.backend} onChange={(v) => update((s) => void (s.hotkeys.backend = v))} options={options} />
        {now?.backend === "portal" && <Button onClick={() => api.openShortcutSettings().catch((e) => say(errorText(e), true))}>Open the desktop’s settings</Button>}
      </Setting>
      {now?.backend === "portal" && all.some(lone) && (
        <Setting>
          <Notice>The desktop can’t use a single key such as Right Ctrl. Allow OpenDictate to read the keyboard above, or choose a combination such as Ctrl+Alt+Space.</Notice>
        </Setting>
      )}
      {os === "macos" && all.some(usesFnKey) && (
        <Setting>
          <Notice>macOS uses the fn key, too. Set System Settings → Keyboard → “Press 🌐 key to” to “Do Nothing”.</Notice>
        </Setting>
      )}
      <Setting
        name="Automation"
        hint={
          os === "macos" ? (
            <>
              For Shortcuts, Raycast or a script: {code("opendictate://toggle")}, {code("opendictate://command")}, {code("opendictate://meeting/call")}, {code("opendictate://meeting/stop")}
            </>
          ) : (
            <>
              For the shortcuts of your desktop or a script: {code("opendictate toggle")}, {code("opendictate command")}, {code("opendictate meeting call")}, {code("opendictate meeting stop")}
            </>
          )
        }
      />
    </>
  );
}

function Updates() {
  const { settings, update: change, system } = useStore();
  const { update, setUpdate, installing, percent, install, failure } = useUpdate();
  const [checking, setChecking] = useState(false);
  // What the last "Check now" came back with, unless that was an update.
  const [answer, setAnswer] = useState<{ ok: boolean; text: string } | null>(null);
  const check = async () => {
    setChecking(true);
    setAnswer(null);
    try {
      const found = await api.checkForUpdates();
      setUpdate(found);
      setAnswer(found ? null : { ok: true, text: "This is the latest version." });
    } catch (e) {
      setAnswer({ ok: false, text: errorText(e) });
    } finally {
      setChecking(false);
    }
  };
  return (
    <Setting
      name="Version"
      hint={
        <span aria-live="polite">
          {failure ? <span className="text-amber">It could not be installed: {failure}</span> : answer && <span className={answer.ok ? "" : "text-amber"}>{answer.text}</span>}
        </span>
      }
    >
      {update ? (
        <>
          <span>
            {system?.version}. {installing ? `Downloading ${update.version}${percent === null ? "…" : `, ${percent}%`}` : `OpenDictate ${update.version} is available.`}
          </span>
          {update.can_install ? (
            <Button primary busy={installing} onClick={install}>
              Update and restart
            </Button>
          ) : (
            <Button onClick={() => openUrl(update.url)}>Download…</Button>
          )}
          <Link onClick={() => openUrl(update.url)}>What’s new</Link>
        </>
      ) : (
        <>
          <span className="selectable">{system?.version}</span>
          <Button busy={checking} onClick={check}>
            Check for updates
          </Button>
        </>
      )}
      <div className="w-full">
        <Check checked={settings.general.check_updates} onChange={(v) => change((s) => void (s.general.check_updates = v))}>
          Look for a new version once a day
        </Check>
      </div>
    </Setting>
  );
}

export function GeneralSettings() {
  const { settings, update, system } = useStore();
  const usable = useUsable();
  const say = useSay();
  const [autostart, setAutostart] = useState(false);
  useEffect(() => void autostartEnabled().then(setAutostart, () => {}), []);
  const env = system?.environment;
  const g = settings.general;
  const overlay = env?.overlay_available ?? true;

  return (
    <>
      <Setting name="Appearance">
        <Select<Theme>
          label="Appearance"
          className="w-72"
          value={g.theme}
          onChange={(v) => update((s) => void (s.general.theme = v))}
          options={[
            { value: "system", label: "As set in the system" },
            { value: "light", label: "Light" },
            { value: "dark", label: "Dark" },
          ]}
        />
      </Setting>
      <Setting
        name="While you speak"
        hint={overlay ? undefined : `Your desktop can’t keep a small window above the others without taking the keyboard away from them, so there are only sounds${g.show_tray_icon ? " and the tray icon" : ""}.`}
      >
        <Check checked={g.show_overlay && overlay} disabled={!overlay} onChange={(v) => update((s) => void (s.general.show_overlay = v))}>
          Show that OpenDictate is listening
        </Check>
        {g.show_overlay && overlay && (
          <Select<OverlayPosition>
            label="Where"
            value={g.overlay_position}
            onChange={(v) => update((s) => void (s.general.overlay_position = v))}
            options={[
              { value: "bottom", label: "at the bottom of the screen" },
              { value: "top", label: "at the top of the screen" },
            ]}
          />
        )}
      </Setting>
      <Setting name="Starting">
        <div>
          <Check
            checked={autostart}
            onChange={(v) =>
              (v ? enableAutostart() : disableAutostart()).then(
                () => setAutostart(v),
                (e) => say(errorText(e), true),
              )
            }
          >
            Open OpenDictate when I log in
          </Check>
          <Check checked={g.start_hidden} onChange={(v) => update((s) => void (s.general.start_hidden = v))}>
            Start without this window
          </Check>
        </div>
      </Setting>
      <Setting name={isMac ? "Menu bar" : "System tray"}>
        <Check
          checked={g.show_tray_icon}
          onChange={(v) => update((s) => void (s.general.show_tray_icon = v))}
          hint={
            g.show_tray_icon
              ? undefined
              : isMac
                ? "Open OpenDictate again from Spotlight or the Finder to get back to this window. While a meeting is recorded, the icon is there in any case."
                : "Start OpenDictate again to get back to this window. While a meeting is recorded, the icon is there in any case."
          }
        >
          Show an icon in the {trayName}
        </Check>
        {!isMac && !g.show_tray_icon && (
          // Save first: a change made a moment ago may still be waiting to be saved.
          <Button onClick={() => api.saveSettings(settings).then(() => api.quit()).catch((e) => say(errorText(e), true))}>Quit OpenDictate</Button>
        )}
      </Setting>
      <Setting name="Dictations">
        <Check checked={g.history_enabled} onChange={(v) => update((s) => void (s.general.history_enabled = v))} hint="On this computer only.">
          Keep a list of what I dictate
        </Check>
      </Setting>

      <Heading className="mb-1 mt-8">System</Heading>
      {env?.os === "macos" && <MacPermissions />}
      {env?.os === "linux" && <LinuxPermissions />}
      <Shortcuts />

      <Heading className="mb-1 mt-8">About</Heading>
      <Updates />
      <Setting name="Licence">
        <span>Free and open source, under the MIT licence.</span>
        <Link onClick={() => openUrl("https://github.com/burakgon/opendictate-desktop")}>GitHub</Link>
      </Setting>
      <Setting name="Start over" hint="Your keys and everything you have recorded stay.">
        <Button
          onClick={async () => {
            const what = "Shortcuts, models, instructions, templates and your vocabulary go back to what they were at first. Your keys, meetings and dictations stay.";
            if (!(await api.confirm("Reset all settings?", what, "Reset"))) return;
            try {
              await api.resetSettings();
              update((s) => fitModels(s, usable));
              say("Everything is as it was at first");
            } catch (e) {
              say(errorText(e), true);
            }
          }}
        >
          Reset all settings…
        </Button>
      </Setting>
    </>
  );
}
