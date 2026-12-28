// A meeting: it is recorded, written down and summed up, and it is kept.

import { useEffect, useState } from "react";
import { Pairs, Pick } from "../../components/controls";
import { Days, Folder, Note } from "../../components/icons";
import { Area, Button, Notice, Text } from "../../components/ui";
import { api, meetings } from "../../lib/api";
import { LANGUAGES } from "../../lib/catalog";
import { computer, isLinux, isMac } from "../../lib/platform";
import { failed } from "../../lib/say";
import { useTemplates } from "../../lib/store";
import { useWorld, type World } from "../settings/parts";
import { MICROPHONE, SPOKEN } from "./Dictate";
import type { Way } from "./parts";

/** Whether calls can be heard on this computer. */
export function Hearing() {
  const [state, setState] = useState<string | null>(null);
  useEffect(() => {
    const look = () => meetings.hearing().then((h) => setState(h.system), console.error);
    look();
    const id = window.setInterval(look, 3000);
    return () => window.clearInterval(id);
  }, []);
  if (state === "denied")
    return (
      <Notice title="OpenDictate may not hear what this Mac plays" action={<Button onClick={() => api.openPrivacySettings("system_audio").catch(failed)}>Open System Settings</Button>}>
        In a call it would only record you. Allow it under Screen & System Audio Recording.
      </Notice>
    );
  if (state === "unsupported")
    return (
      <Notice title="Only your microphone can be recorded here">{`To hear the others in a call, OpenDictate needs ${isMac ? "macOS 14.4 or later" : "parec, from the package pulseaudio-utils or libpulse"}.`}</Notice>
    );
  return null;
}

function TemplateOf() {
  const { settings, update } = useWorld();
  const templates = useTemplates();
  return <Pick label="Meeting type" value={settings.meetings.template} set={(v) => update((s) => void (s.meetings.template = v))} options={templates.map((t) => ({ value: t.id, name: t.name || "Untitled" }))} />;
}

async function pick({ settings, update }: World) {
  try {
    const chosen = await api.pickFolder(settings.meetings.folder);
    if (chosen) update((s) => void (s.meetings.folder = chosen));
  } catch (e) {
    failed(e);
  }
}

const KEEP = [
  { value: "0", name: "Until transcribed" },
  { value: "7", name: "1 week" },
  { value: "30", name: "30 days" },
  { value: "90", name: "90 days" },
  { value: "forever", name: "Forever" },
];
const QUIET = [5, 10, 15, 30, 60];

const asksFirst = ({ settings: s }: World) => (isMac || isLinux) && s.meetings.remind;

export const Meet: Way = {
  of: "meetings",
  title: "How a meeting is written down",
  steps: [
    {
      id: "records",
      does: (w) => (asksFirst(w) ? "Asks" : "Records"),
      title: "Recording",
      sign: <i className="dot" />,
      says: (w) => (asksFirst(w) ? "to record when a call starts" : "when you press the button"),
      cards: [
        {
          rows: {
            remind: {
              name: "Ask to record when a call starts",
              why: "Zoom, Meet, Teams and others. It never records without asking.",
              when: () => isMac || isLinux,
              on: ({ settings: s }) => s.meetings.remind,
              turn: ({ update }, v) => update((s) => void (s.meetings.remind = v)),
              words: "reminder zoom teams meet",
            },
            quiet: {
              name: "Stop when nobody speaks",
              control: ({ settings: s, update }) => (
                <Pick
                  label="Stop when nobody speaks"
                  value={String(s.meetings.quiet_minutes)}
                  set={(v) => update((s) => void (s.meetings.quiet_minutes = Number(v)))}
                  options={[...QUIET.map((n) => ({ value: String(n), name: `For ${n} minutes` })), { value: "0", name: "Never" }]}
                />
              ),
              words: "silence stop automatic end by itself",
            },
          },
        },
        {
          rows: {
            mic: { ...MICROPHONE, why: "The same one as for dictation." },
            meetingLanguage: {
              name: "Spoken in meetings",
              title: "The language of meetings",
              control: ({ settings: s, update }) => (
                <Pick label="The language of meetings" value={s.meetings.language} set={(v) => update((s) => void (s.meetings.language = v))} options={[{ value: "", name: "Same as dictation" }, ...SPOKEN]} />
              ),
              words: "language transcript",
              options: LANGUAGES.map((l) => l.name),
            },
          },
        },
      ],
    },
    { id: "writes", does: "Writes it down", job: "meeting_speech", called: "Transcript model" },
    { id: "sums", does: "Sums it up", job: "meeting_text", called: "Summary model", about: "Topics, decisions and to-dos. It also answers your questions about meetings." },
    {
      id: "summary",
      does: "Summary",
      sign: <Note size={15} />,
      says: ({ settings: s }) => (s.meetings.record_language ? `in ${s.meetings.record_language}` : "in the meeting’s language"),
      when: ({ settings: s }) => !!s.meetings.llm.provider,
      cards: [
        {
          rows: {
            written: {
              name: "Language",
              title: "Language of the summaries",
              control: ({ settings: s, update }) => (
                <Pick
                  label="Language of the summaries"
                  value={s.meetings.record_language}
                  set={(v) => update((s) => void (s.meetings.record_language = v))}
                  options={[{ value: "", name: "The language of the meeting" }, ...LANGUAGES.filter((l) => l.code !== "auto").map((l) => ({ value: l.name, name: l.name }))]}
                />
              ),
              words: "language translate summary",
              options: LANGUAGES.map((l) => l.name),
            },
            me: {
              name: "My name",
              why: "So it knows which tasks are yours.",
              control: ({ settings: s, update }) => <Text value={s.meetings.my_name} placeholder="Your name" aria-label="Your name" onChange={(e) => update((s) => void (s.meetings.my_name = e.target.value))} />,
              words: "speaker you me user",
            },
            check: {
              name: "Double-check it",
              title: "Double-check summaries",
              why: "Finds what is wrong or missing. Takes a little longer and uses the AI twice.",
              on: ({ settings: s }) => s.meetings.check,
              turn: ({ update }, v) => update((s) => void (s.meetings.check = v)),
              words: "second look verify check",
            },
            always: {
              name: "Instructions for summaries",
              fold: true,
              below: ({ settings: s, update }) => (
                <div className="writes-in">
                  <Area minRows={2} value={s.meetings.instructions} placeholder="Keep it short. Always name the customer." aria-label="Instructions for summaries" onChange={(e) => update((s) => void (s.meetings.instructions = e.target.value))} />
                </div>
              ),
              words: "instructions prompt wishes always",
            },
          },
        },
        {
          rows: {
            template: { name: "Meeting type", why: "It shows by itself whether it was a stand-up, an interview or something else. You can change it below the title of each meeting.", control: () => <TemplateOf />, words: "template structure kind" },
            templates: {
              name: "Your own meeting types",
              why: "For meetings that need a structure of their own. They are recognized, too.",
              fold: true,
              below: ({ settings: s, update }) => (
                <Pairs
                  long
                  list={s.meetings.templates}
                  get={(t) => [t.name, t.prompt]}
                  put={(i, which, v) => update((s) => void (s.meetings.templates[i][which ? "prompt" : "name"] = v))}
                  names={["Name", "Which topics there should be, and what matters"]}
                  add="Add a meeting type"
                  onAdd={() => update((s) => void s.meetings.templates.push({ id: `own-${Date.now().toString(36)}`, name: "", prompt: "" }))}
                  onRemove={(i) =>
                    update((s) => {
                      const [gone] = s.meetings.templates.splice(i, 1);
                      if (s.meetings.template === gone.id) s.meetings.template = "auto";
                    })
                  }
                />
              ),
              words: "template structure custom",
            },
          },
        },
      ],
    },
    {
      id: "keeps",
      does: "Keeps",
      title: "What is kept",
      sign: <Days size={15} />,
      says: ({ settings: s }) => (s.meetings.keep_audio_days === null ? "the recording, too" : s.meetings.keep_audio_days ? `the recording for ${s.meetings.keep_audio_days === 7 ? "a week" : `${s.meetings.keep_audio_days} days`}` : "the text, not the recording"),
      cards: [
        {
          rows: {
            keep: {
              name: "Keep recordings",
              why: `Only on this ${computer}. The transcript always stays.`,
              control: ({ settings: s, update }) => (
                <Pick
                  label="Keep recordings"
                  value={s.meetings.keep_audio_days === null ? "forever" : String(s.meetings.keep_audio_days)}
                  set={(v) => update((s) => void (s.meetings.keep_audio_days = v === "forever" ? null : Number(v)))}
                  options={KEEP}
                />
              ),
              words: "audio sound recording delete storage days privacy",
            },
            folder: {
              name: "Save a copy in a folder",
              why: "Every meeting as a Markdown file, for Obsidian and other apps. It follows what you change here, until you change the file itself.",
              on: ({ settings: s }) => !!s.meetings.folder,
              turn: (w, v) => (v ? pick(w) : w.update((s) => void (s.meetings.folder = ""))),
              below: (w) =>
                w.settings.meetings.folder && (
                  <button type="button" className="where" onClick={() => pick(w)}>
                    <Folder /> <bdi title={w.settings.meetings.folder}>{w.settings.meetings.folder}</bdi> <span>Change…</span>
                  </button>
                ),
              words: "export markdown obsidian save",
            },
          },
        },
      ],
    },
  ],
};
