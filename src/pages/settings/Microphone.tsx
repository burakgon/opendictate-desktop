import { useEffect, useRef, useState } from "react";
import { Close } from "../../components/icons";
import { Button, IconButton, Pick, Text } from "../../components/ui";
import { api, errorText, useEvent } from "../../lib/api";
import { LANGUAGES } from "../../lib/catalog";
import { isEnter } from "../../lib/keys";
import { useLeaving } from "../../lib/leaving";
import { useStore } from "../../lib/store";
import { usePaint } from "../../lib/theme";
import { drawBars, NOBODY } from "../../lib/voices";
import { useWorld, type PageOf } from "./parts";

/** Whether the microphone hears anything, shown by a line that moves. `auto`: without being asked. */
export function Meter({ auto }: { auto?: boolean }) {
  const { settings, system, os } = useWorld();
  const { refreshSystem } = useStore();
  const chosen = settings.audio.input_device;
  const allowed = system?.environment.microphone;
  const [on, setOn] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const heard = useRef<number[]>([]);

  const start = async () => {
    setProblem(null);
    try {
      await api.micTest(true, chosen);
      setOn(true);
    } catch (e) {
      setOn(false);
      setProblem(errorText(e));
    }
  };
  const stop = () => {
    setOn(false);
    api.micTest(false).catch(() => {});
  };
  useEffect(() => {
    if (auto) start();
    return () => void api.micTest(false).catch(() => {});
  }, []);
  // Another microphone, while this one is tried.
  const before = useRef(chosen);
  useEffect(() => {
    if (before.current !== chosen && (on || problem)) start();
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

  const draw = () => {
    const c = canvas.current;
    if (!c?.clientWidth) return;
    const w = c.clientWidth;
    const n = Math.floor((w + 3) / 7);
    const bars = Array.from({ length: n }, (_, i) => {
      const v = heard.current[heard.current.length - n + i] ?? 0;
      return { who: v > 0.03 ? 0 : NOBODY, v, t: 0, line: null };
    });
    drawBars(c, bars, { w, h: 64, pitch: 7, thick: 4, floor: 4, tone: (_, i) => Math.min(1, 0.15 + i / 9) });
  };
  usePaint(draw);
  useEffect(() => {
    if (!on) heard.current = [];
    draw();
  }, [on]);
  useEvent<number>("od://mic-level", (level) => {
    heard.current = [...heard.current.slice(-400), Math.min(1, Math.sqrt(Math.max(0, level)) * 3.2)];
    draw();
  });

  const denied = os === "macos" && (allowed === "denied" || allowed === "restricted");
  const [title, text] = on
    ? ["Say something.", "The line moves when OpenDictate hears you."]
    : denied
      ? ["OpenDictate may not listen.", "Allow it under Microphone in the System Settings."]
      : problem
        ? ["That didn’t work.", problem]
        : ["Does it hear you?", "Test the microphone, and watch the line."];
  return (
    <div className="hero">
      <div className="meter">
        <canvas ref={canvas} aria-hidden="true" />
        <i className="beam" />
      </div>
      <dl>
        <div>
          <dt>{title}</dt> <dd>{text}</dd>
        </div>
        {denied ? <Button onClick={() => api.openPrivacySettings("microphone")}>Open System Settings</Button> : <Button onClick={() => (on ? stop() : start())}>{on ? "Stop" : "Test"}</Button>}
      </dl>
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
      onChange={(v) => update((s) => void (s.audio.input_device = v))}
      options={[
        { value: "", label: "As set in the system" },
        ...devices.map((d) => ({ value: d.id, label: d.label })),
        ...(chosen && !devices.some((d) => d.id === chosen) ? [{ value: chosen, label: chosen, note: "Not connected" }] : []),
      ]}
    />
  );
}

const SPOKEN = LANGUAGES.map((l) => ({ value: l.code, label: l.code === "auto" ? "Whatever I speak" : l.name }));

/** Words, one by one. They are stored in a line, with commas in between. */
function Words() {
  const { settings, update } = useWorld();
  const [fresh, setFresh] = useState("");
  const parts = (text: string) => text.split(/[,;\n]/).map((t) => t.trim()).filter(Boolean);
  const words = [...new Set(parts(settings.dictation.vocabulary))];
  const save = (list: string[]) => update((s) => void (s.dictation.vocabulary = [...new Set(list)].join(", ")));
  const take = (text: string) => {
    if (parts(text).length) save([...words, ...parts(text)]);
    setFresh("");
  };
  useLeaving((over) => over && take(fresh));
  return (
    <div className="words">
      {words.map((w) => (
        <span key={w}>
          {w}
          <IconButton className="less" label={`Remove ${w}`} onClick={() => save(words.filter((x) => x !== w))}>
            <Close />
          </IconButton>
        </span>
      ))}
      <Text
        value={fresh}
        placeholder="Add a word"
        aria-label="Add a word"
        // With a comma the next one begins. That also holds for a whole list that is pasted.
        onChange={(e) => (/[,;]/.test(e.target.value) ? take(e.target.value) : setFresh(e.target.value))}
        onKeyDown={(e) => isEnter(e) && take(fresh)}
        // Unless it is another window that is in front now: the word may not be finished.
        onBlur={(e) => document.activeElement !== e.currentTarget && take(fresh)}
      />
    </div>
  );
}

export const Microphone: PageOf = {
  tab: "microphone",
  name: "Microphone and language",
  state: ({ settings: s }) => `${s.audio.input_device ? "Own microphone" : "System microphone"}, ${languageOf(s.dictation.language)}`,
  picture: () => <Meter />,
  cards: [
    {
      rows: {
        mic: { name: "Microphone", control: () => <Devices />, words: "input device sound airpods headset" },
        language: {
          name: "You speak",
          hint: "Choosing the language makes recognition a little quicker and more reliable.",
          control: ({ settings: s, update }) => <Pick label="The language you speak" value={s.dictation.language || "auto"} onChange={(v) => update((s) => void (s.dictation.language = v))} options={SPOKEN} />,
          words: "language",
          options: LANGUAGES.map((l) => l.name),
        },
        meetingLanguage: {
          name: "In meetings",
          control: ({ settings: s, update }) => (
            <Pick
              label="The language of meetings"
              value={s.meetings.language}
              onChange={(v) => update((s) => void (s.meetings.language = v))}
              options={[{ value: "", label: "The same" }, ...SPOKEN.map((l) => (l.value === "auto" ? { ...l, label: "Whatever is spoken" } : l))]}
            />
          ),
          words: "language transcript",
        },
      },
    },
    {
      rows: {
        names: { name: "Names and terms", hint: "Words that are often misheard, for dictation and for meetings.", below: () => <Words />, words: "vocabulary dictionary words spelling misheard" },
        me: {
          name: "Your name",
          hint: "How you appear in transcripts and summaries.",
          control: ({ settings: s, update }) => <Text value={s.meetings.my_name} placeholder="Your name" aria-label="Your name" onChange={(e) => update((s) => void (s.meetings.my_name = e.target.value))} />,
          words: "speaker",
        },
      },
    },
  ],
};

const languageOf = (code: string) => (!code || code === "auto" ? "any language" : (LANGUAGES.find((l) => l.code === code)?.name ?? code));
