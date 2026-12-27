import { useEffect, useRef, useState } from "react";
import { Pick } from "../../components/controls";
import { full, listens, Moon, none } from "../../components/Moon";
import { Swap } from "../../components/parts";
import { Button, Text } from "../../components/ui";
import { api, errorText, useEvent } from "../../lib/api";
import { LANGUAGES } from "../../lib/catalog";
import { isMac } from "../../lib/platform";
import { failed } from "../../lib/say";
import { useStore } from "../../lib/store";
import { useWorld, type PageOf } from "./parts";

/** Below this it is a quiet room. */
const FLOOR = 0.004;
/** The moon hears whoever speaks. `auto`: without being asked. `heard` is told once it does. */
export function Meter({ auto, size = 72, heard }: { auto?: boolean; size?: number; heard?: () => void }) {
  const { settings, system, os } = useWorld();
  const { refreshSystem } = useStore();
  const chosen = settings.audio.input_device;
  const allowed = system?.environment.microphone;
  const [on, setOn] = useState(false);
  const [works, setWorks] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const level = useRef(0);
  const spoken = useRef(0);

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
  useEffect(() => {
    if (auto) start();
    return () => void api.micTest(false).catch(() => {});
  }, []);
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
    if (now > 0.2 && ++spoken.current === 12) {
      setWorks(true);
      heard?.();
    }
  });
  useEffect(() => {
    if (!on) level.current = 0;
  }, [on]);

  const denied = os === "macos" && (allowed === "denied" || allowed === "restricted");
  const [title, text] = on
    ? works
      ? ["Your microphone works.", "The louder you speak, the fuller the moon."]
      : ["Say something.", "The louder you speak, the fuller the moon."]
    : denied
      ? ["OpenDictate may not listen.", "Allow it under Microphone in System Settings."]
      : problem
        ? waiting
          ? ["macOS asks for your permission.", "Allow it, and say something."]
          : ["That didn’t work.", problem]
        : works
          ? ["Your microphone works.", "It has stopped listening."]
          : ["Does it hear you?", "Try it, and watch the moon."];
  return (
    <div className="try bare">
      <Moon tile size={size} rows={13} stiff={420} step={0} goal={on ? listens(() => level.current) : works ? full() : none} of={on ? "on" : works} live={on} />
      <div>
        <p className="lead">
          <Swap text={title} />
        </p>
        <p className="hint">
          <Swap text={text} />
        </p>
      </div>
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
  );
}

function Devices() {
  const { settings, update } = useWorld();
  const [devices, setDevices] = useState<{ id: string; label: string }[]>([]);
  useEffect(() => void api.inputDevices().then(setDevices, console.error), []);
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

const SPOKEN = LANGUAGES.map((l) => ({ value: l.code, name: l.code === "auto" ? "Detect automatically" : l.name }));

export const Microphone: PageOf = {
  tab: "microphone",
  cards: [
    {
      rows: {
        test: { title: "Test the microphone", below: () => <Meter />, words: "try level hear" },
        mic: { name: "Microphone", title: "Choose a microphone", control: () => <Devices />, words: "input device sound airpods headset" },
        trim: {
          name: "Skip silence",
          hint: "What you don’t say before and after is left out, so it’s faster.",
          on: ({ settings: s }) => s.audio.trim_silence,
          turn: ({ update }, v) => update((s) => void (s.audio.trim_silence = v)),
          words: "trim silence pauses",
        },
      },
    },
    {
      title: "Languages",
      note: "Choosing the language makes it a little faster and more accurate.",
      rows: {
        language: {
          name: "I speak",
          title: "The language you speak",
          control: ({ settings: s, update }) => <Pick label="The language you speak" value={s.dictation.language || "auto"} set={(v) => update((s) => void (s.dictation.language = v))} options={SPOKEN} />,
          words: "language",
          options: LANGUAGES.map((l) => l.name),
        },
        meetingLanguage: {
          name: "In meetings",
          title: "The language of meetings",
          control: ({ settings: s, update }) => (
            <Pick label="The language of meetings" value={s.meetings.language} set={(v) => update((s) => void (s.meetings.language = v))} options={[{ value: "", name: "Same as dictation" }, ...SPOKEN]} />
          ),
          words: "language transcript",
          options: LANGUAGES.map((l) => l.name),
        },
      },
    },
    {
      rows: {
        me: {
          name: "My name",
          hint: "To know which tasks are yours.",
          control: ({ settings: s, update }) => <Text value={s.meetings.my_name} placeholder="Your name" aria-label="Your name" onChange={(e) => update((s) => void (s.meetings.my_name = e.target.value))} />,
          words: `speaker you me ${isMac ? "" : "user"}`,
        },
      },
    },
  ],
};
