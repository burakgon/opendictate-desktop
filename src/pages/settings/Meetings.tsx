import { useEffect, useState } from "react";
import { Area, Button, Notice, Pick, Toggle } from "../../components/ui";
import { api, errorText, meetings, type Template } from "../../lib/api";
import { LANGUAGES } from "../../lib/catalog";
import { computer, isMac } from "../../lib/platform";
import { Pairs, useWorld, type PageOf } from "./parts";

/** Whether calls can be heard on this computer. */
function Hearing() {
  const [state, setState] = useState<string | null>(null);
  useEffect(() => {
    const look = () => meetings.hearing().then((h) => setState(h.system), console.error);
    look();
    const id = window.setInterval(look, 3000);
    return () => window.clearInterval(id);
  }, []);
  if (state === "denied")
    return (
      <Notice title="OpenDictate may not hear what this Mac plays" action={<Button onClick={() => api.openPrivacySettings("system_audio")}>Open System Settings</Button>}>
        In a call it would only record you. Allow it under Screen & System Audio Recording.
      </Notice>
    );
  if (state === "unsupported")
    return (
      <Notice title="Calls can’t be recorded here">
        {isMac ? "That needs macOS 14.4 or later. Meetings in the room can be recorded." : "That needs parec, from the package pulseaudio-utils. Meetings in the room can be recorded without it."}
      </Notice>
    );
  return null;
}

function TemplateOf() {
  const { settings, update } = useWorld();
  const [templates, setTemplates] = useState<Template[]>([]);
  const own = JSON.stringify(settings.meetings.templates);
  useEffect(() => {
    // Saved a moment after they were changed.
    const id = window.setTimeout(() => meetings.templates().then(setTemplates, console.error), templates.length ? 600 : 0);
    return () => window.clearTimeout(id);
  }, [own]);
  const value = settings.meetings.template;
  return (
    <Pick
      label="Template"
      value={value}
      onChange={(v) => update((s) => void (s.meetings.template = v))}
      shown={templates.find((t) => t.id === value)?.name || (templates.length ? "Untitled" : "")}
      options={templates.map((t) => ({ value: t.id, label: t.name || "Untitled" }))}
    />
  );
}

function Folder() {
  const { settings, update } = useWorld();
  const { folder } = settings.meetings;
  const pick = async () => {
    try {
      const chosen = await api.pickFolder(folder);
      if (chosen) update((s) => void (s.meetings.folder = chosen));
    } catch (e) {
      console.error(errorText(e));
    }
  };
  if (!folder) return <Button onClick={pick}>Choose a folder…</Button>;
  return (
    <>
      <span className="path selectable" title={folder}>
        {folder}
      </span>
      <Button onClick={pick}>Change…</Button>
      <Button onClick={() => update((s) => void (s.meetings.folder = ""))}>Don’t save</Button>
    </>
  );
}

const KEEP = [
  { value: "0", label: "Until it is written down" },
  { value: "7", label: "For a week" },
  { value: "30", label: "For 30 days" },
  { value: "90", label: "For 90 days" },
  { value: "forever", label: "Until I delete it" },
];
const kept = (days: number | null) => (days === null ? "forever" : String(days));

export const Meetings: PageOf = {
  tab: "meetings",
  name: "Meetings",
  state: ({ settings: s }) => {
    const days = s.meetings.keep_audio_days;
    if (days === 0) return "Sound is not kept";
    return days === null ? "Sound is kept" : `Sound kept ${KEEP.find((k) => k.value === kept(days))?.label.toLowerCase() ?? `for ${days} days`}`;
  },
  notices: () => <Hearing />,
  cards: [
    {
      title: "Recording",
      rows: {
        remind: {
          name: "Ask whether to record when a call begins",
          hint: "Only looks at which app uses the microphone, not at what is said.",
          when: () => isMac,
          control: ({ settings: s, update }) => <Toggle label="Reminder" checked={s.meetings.remind} onChange={(v) => update((s) => void (s.meetings.remind = v))} />,
          words: "reminder zoom teams meet",
        },
        quiet: {
          name: "End by itself",
          control: ({ settings: s, update }) => (
            <Pick
              label="End by itself"
              value={String(s.meetings.quiet_minutes)}
              onChange={(v) => update((s) => void (s.meetings.quiet_minutes = Number(v)))}
              options={[...[5, 10, 15, 30, 60].map((n) => ({ value: String(n), label: `After ${n} minutes without a word` })), { value: "0", label: "Never" }]}
            />
          ),
          words: "silence stop automatic",
        },
      },
    },
    {
      title: "Summary",
      rows: {
        written: {
          name: "Written in",
          control: ({ settings: s, update }) => (
            <Pick
              label="The language of summaries"
              value={s.meetings.record_language}
              onChange={(v) => update((s) => void (s.meetings.record_language = v))}
              options={[{ value: "", label: "The language of the meeting" }, ...LANGUAGES.filter((l) => l.code !== "auto").map((l) => ({ value: l.name, label: l.name }))]}
            />
          ),
          words: "language translate summary",
          options: LANGUAGES.map((l) => l.name),
        },
        template: { name: "Template", hint: "You can choose another one for each meeting.", control: () => <TemplateOf />, words: "structure" },
        templates: {
          name: "Your own templates",
          hint: ({ settings: s }) =>
            s.meetings.templates
              .map((t) => t.name)
              .filter(Boolean)
              .join(", ") || "For meetings that need a structure of their own.",
          fold: true,
          below: ({ settings: s, update }) => (
            <Pairs
              long
              list={s.meetings.templates}
              get={(t) => [t.name, t.prompt]}
              set={(i, which, v) => update((s) => void (s.meetings.templates[i][which ? "prompt" : "name"] = v))}
              names={["Name", "Which topics there should be, and what matters"]}
              add="Add a template"
              onAdd={() => update((s) => void s.meetings.templates.push({ id: `own-${Date.now().toString(36)}`, name: "", prompt: "" }))}
              onRemove={(i) =>
                update((s) => {
                  const [gone] = s.meetings.templates.splice(i, 1);
                  if (s.meetings.template === gone.id) s.meetings.template = "auto";
                })
              }
            />
          ),
          words: "structure custom",
        },
        always: {
          name: "For every summary",
          wide: true,
          control: ({ settings: s, update }) => (
            <Area minRows={2} value={s.meetings.instructions} placeholder="Keep it short. Always name the customer." aria-label="Wishes for every summary" onChange={(e) => update((s) => void (s.meetings.instructions = e.target.value))} />
          ),
          words: "instructions prompt wishes always",
        },
        check: {
          name: "Check it against what was said",
          hint: "Finds what is wrong or missing. Takes a little longer and about twice as many tokens.",
          control: ({ settings: s, update }) => <Toggle label="Check every summary" checked={s.meetings.check} onChange={(v) => update((s) => void (s.meetings.check = v))} />,
          words: "second look verify",
        },
      },
    },
    {
      title: "What is kept",
      rows: {
        keep: {
          name: "The sound",
          hint: `It stays on this ${computer}. Without it, you can’t listen to a passage again.`,
          control: ({ settings: s, update }) => (
            <Pick label="Keep the sound" value={kept(s.meetings.keep_audio_days)} onChange={(v) => update((s) => void (s.meetings.keep_audio_days = v === "forever" ? null : Number(v)))} options={KEEP} />
          ),
          words: "audio recording delete storage days privacy",
        },
        folder: {
          name: "A copy in a folder",
          hint: "A Markdown file for each meeting, for Obsidian and the like. It follows what you change here, until you change the file itself.",
          control: () => <Folder />,
          words: "export markdown obsidian save",
        },
      },
    },
  ],
};
