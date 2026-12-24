import { useEffect, useRef, useState } from "react";
import { HotkeyRecorder } from "../../components/HotkeyRecorder";
import { Close } from "../../components/icons";
import { ModelLine } from "../../components/ModelPicker";
import { Wave } from "../../components/Wave";
import { Area, Button, Check, Choice, Heading, IconButton, Link, Select, Setting, Slider, Text } from "../../components/ui";
import { api, errorText, useDefaultPrompts, useEvent, type HotkeyMode, type OutputMethod, type PasteShortcut } from "../../lib/api";
import { LANGUAGES } from "../../lib/catalog";
import { sameAccelerator } from "../../lib/keys";
import { useStore } from "../../lib/store";

export const MODES: { value: HotkeyMode; label: string }[] = [
  { value: "hybrid", label: "Tap to start and stop, or hold while you speak" },
  { value: "toggle", label: "Tap to start and stop" },
  { value: "hold", label: "Hold while you speak" },
];

/** Which microphone, and whether it hears anything. */
function Microphone() {
  const { settings, update, system, refreshSystem } = useStore();
  const [devices, setDevices] = useState<{ id: string; label: string }[]>([]);
  const [on, setOn] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const allowed = system?.environment.microphone;
  const chosen = settings.audio.input_device;

  useEffect(() => {
    api.inputDevices().then(setDevices);
    return () => void api.micTest(false).catch(() => {});
  }, []);
  const start = async (device = chosen) => {
    setProblem(null);
    try {
      await api.micTest(true, device);
      setOn(true);
    } catch (e) {
      setOn(false);
      setProblem(errorText(e));
    }
  };
  // After a minute it ends by itself.
  useEvent("od://mic-test-over", () => setOn(false));
  // macOS: the first test shows the permission prompt; carry on once it is answered.
  const waiting = !on && !!problem && allowed === "undetermined";
  useEffect(() => {
    if (!waiting) return;
    const id = window.setInterval(refreshSystem, 1000);
    return () => window.clearInterval(id);
  }, [waiting, refreshSystem]);
  const before = useRef(allowed);
  useEffect(() => {
    if (before.current === "undetermined" && allowed === "granted" && problem) start();
    before.current = allowed;
  }, [allowed]);

  return (
    <Setting name="Microphone" hint={problem ? <span className="text-amber">{problem}</span> : on ? "Say something: the line should move." : undefined}>
      <Select
        label="Microphone"
        className="w-72"
        value={chosen}
        onChange={(v) => {
          update((s) => void (s.audio.input_device = v));
          if (on) start(v);
        }}
        options={[
          { value: "", label: "As set in the system" },
          ...devices.map((d) => ({ value: d.id, label: d.label })),
          ...(chosen && !devices.some((d) => d.id === chosen) ? [{ value: chosen, label: `${chosen} (not connected)` }] : []),
        ]}
      />
      <Button
        onClick={() => {
          if (!on) return start();
          setOn(false);
          api.micTest(false).catch(() => {});
        }}
      >
        {on ? "Stop" : "Test"}
      </Button>
      {on && <Wave event="od://mic-level" bars={22} />}
    </Setting>
  );
}

export function DictationSettings() {
  const { settings, update, system } = useStore();
  const defaults = useDefaultPrompts();
  const [prompt, setPrompt] = useState(false);
  const os = system?.environment.os;
  const { dictation: d, hotkeys: h, output: o, audio: a } = settings;
  const shared = settings.command.enabled && sameAccelerator(h.dictate, h.command);

  return (
    <>
      <Setting name="Shortcut" hint={shared ? "Tap it to dictate, tap again to finish. The same key held down gives a command." : undefined}>
        <HotkeyRecorder value={h.dictate} os={os} onChange={(v) => update((s) => void (s.hotkeys.dictate = v))} />
        {!shared && <Select label="How the shortcut works" value={h.dictate_mode} onChange={(v) => update((s) => void (s.hotkeys.dictate_mode = v))} options={MODES} />}
      </Setting>
      <Microphone />
      <Setting name="Language" hint="Choosing the language makes recognition a little quicker and more reliable.">
        <Select
          label="Language"
          className="w-72"
          value={d.language || "auto"}
          onChange={(v) => update((s) => void (s.dictation.language = v))}
          options={LANGUAGES.map((l) => ({ value: l.code, label: l.code === "auto" ? "Whatever I speak" : l.name }))}
        />
      </Setting>
      <Setting name="Names and terms" hint="Words that are often misheard, separated by commas. They are used for meetings, too.">
        <Area minRows={2} aria-label="Names and terms" value={d.vocabulary} placeholder="Iyzico, Kubernetes, Ayşegül" onChange={(e) => update((s) => void (s.dictation.vocabulary = e.target.value))} />
      </Setting>
      <Setting name="Written down by">
        <ModelLine job="dictation" value={d.stt} />
      </Setting>

      <Heading className="mb-1 mt-8">What is typed</Heading>
      <Setting name="Clean-up">
        <Check
          checked={d.polish}
          onChange={(v) => update((s) => void (s.dictation.polish = v))}
          hint={
            <>
              Punctuation, false starts and “um”s are taken care of, and what you say about the form is followed: “new paragraph”, “make that a list”, “scratch that”. If it fails, you get
              exactly what was heard.{" "}
              <Link onClick={() => setPrompt(!prompt)}>{prompt ? "Hide the instructions" : "Change the instructions"}</Link>
            </>
          }
        >
          Turn what I say into clean text
        </Check>
      </Setting>
      {prompt && (
        <Setting
          hint={
            d.polish_prompt ? (
              <Link onClick={() => update((s) => void (s.dictation.polish_prompt = ""))}>Back to the original</Link>
            ) : undefined
          }
        >
          <Area
            minRows={8}
            className="font-mono text-small"
            aria-label="Instructions for the clean-up"
            value={d.polish_prompt || defaults?.polish || ""}
            onChange={(e) => update((s) => void (s.dictation.polish_prompt = e.target.value))}
          />
        </Setting>
      )}
      <Setting name="Replacements" hint={d.replacements.length ? undefined : "For example “my address” by your address. Also for words that keep being misheard."}>
        <div className="flex w-full flex-col items-start gap-2">
          {d.replacements.map((r, i) => (
            <div key={i} className="flex w-full items-center gap-2">
              <Text value={r.from} placeholder="When I say" aria-label="When I say" onChange={(e) => update((s) => void (s.dictation.replacements[i].from = e.target.value))} />
              <span className="shrink-0 text-ink-2">by</span>
              <Text value={r.to} placeholder="Type this" aria-label="Type this" onChange={(e) => update((s) => void (s.dictation.replacements[i].to = e.target.value))} />
              <IconButton label="Remove" onClick={() => update((s) => void s.dictation.replacements.splice(i, 1))}>
                <Close size={14} />
              </IconButton>
            </div>
          ))}
          <Button onClick={() => update((s) => void s.dictation.replacements.push({ from: "", to: "" }))}>Add</Button>
        </div>
      </Setting>
      <Setting name="Insert it by">
        <Choice<OutputMethod>
          value={o.method}
          onChange={(v) => update((s) => void (s.output.method = v))}
          options={[
            { value: "paste", label: "Pasting", hint: "Quick, works in every language" },
            { value: "type", label: "Typing it key by key", hint: os === "linux" ? "Falls back to pasting on Linux" : "Leaves the clipboard alone, slower for long texts" },
            { value: "clipboard", label: "Only copying it", hint: "You paste it yourself" },
          ]}
        />
      </Setting>
      {o.method === "paste" && (
        <Setting name="Paste with">
          <Select<PasteShortcut>
            label="Paste with"
            className="w-72"
            value={os === "macos" && o.paste_shortcut !== "ctrl_shift_v" ? "auto" : o.paste_shortcut}
            onChange={(v) => update((s) => void (s.output.paste_shortcut = v))}
            options={
              os === "macos"
                ? [
                    { value: "auto", label: "⌘V" },
                    { value: "ctrl_shift_v", label: "⇧⌘V, without formatting" },
                  ]
                : [
                    { value: "auto", label: "Whatever the app expects" },
                    { value: "ctrl_v", label: "Ctrl+V" },
                    { value: "ctrl_shift_v", label: "Ctrl+Shift+V, for terminals" },
                    { value: "shift_insert", label: "Shift+Insert" },
                  ]
            }
          />
        </Setting>
      )}
      <Setting name="Afterwards">
        <div>
          {o.method !== "clipboard" && (
            <Check checked={o.restore_clipboard} onChange={(v) => update((s) => void (s.output.restore_clipboard = v))}>
              Put back what was on the clipboard
            </Check>
          )}
          <Check checked={d.trailing_space} onChange={(v) => update((s) => void (s.dictation.trailing_space = v))}>
            Add a space, so that the next sentence can follow
          </Check>
        </div>
      </Setting>

      <Heading className="mb-1 mt-8">While you speak</Heading>
      <Setting name="Sounds">
        <Check checked={a.sounds} onChange={(v) => update((s) => void (s.audio.sounds = v))}>
          Play a sound when recording starts and stops
        </Check>
        {a.sounds && (
          <div className="flex w-full items-center gap-3 pl-[22px]">
            <Slider label="Volume" value={a.sound_volume} min={0.05} max={1} step={0.05} onChange={(v) => update((s) => void (s.audio.sound_volume = v))} />
            <Link onClick={() => api.playSound("start")}>Listen</Link>
          </div>
        )}
      </Setting>
      <Setting name="Recording">
        <div>
          <Check checked={h.escape_cancels} onChange={(v) => update((s) => void (s.hotkeys.escape_cancels = v))}>
            Escape throws the recording away
          </Check>
          <Check checked={a.trim_silence} onChange={(v) => update((s) => void (s.audio.trim_silence = v))}>
            Leave out the silence before and after
          </Check>
          {os === "linux" && (
            <Check checked={a.pause_media} onChange={(v) => update((s) => void (s.audio.pause_media = v))}>
              Pause music and videos
            </Check>
          )}
        </div>
      </Setting>
      <Setting name="Stop after">
        <Select
          label="Longest recording"
          value={String(a.max_seconds)}
          onChange={(v) => update((s) => void (s.audio.max_seconds = Number(v)))}
          options={[60, 180, 300, 600, 1200].map((n) => ({ value: String(n), label: n === 60 ? "1 minute" : `${n / 60} minutes` }))}
        />
      </Setting>
    </>
  );
}
