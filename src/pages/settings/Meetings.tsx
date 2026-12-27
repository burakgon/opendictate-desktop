import { useEffect, useState } from "react";
import { Pairs, Pick } from "../../components/controls";
import { HotkeyRecorder } from "../../components/HotkeyRecorder";
import { Folder } from "../../components/icons";
import { Area, Button, Notice } from "../../components/ui";
import { api, meetings, type Template } from "../../lib/api";
import { LANGUAGES } from "../../lib/catalog";
import { computer, isMac } from "../../lib/platform";
import { failed } from "../../lib/say";
import { useWorld, type PageOf, type World } from "./parts";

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
      <Notice title="OpenDictate may not hear what this Mac plays" action={<Button onClick={() => api.openPrivacySettings("system_audio").catch(failed)}>Open System Settings</Button>}>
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

export const Meetings: PageOf = {
  tab: "meetings",
  notices: () => <Hearing />,
  cards: [
    {
      rows: {
        remind: {
          name: "Ask to record when a call starts",
          hint: "Zoom, Meet, Teams and others. It never records without asking.",
          when: () => isMac,
          on: ({ settings: s }) => s.meetings.remind,
          turn: ({ update }, v) => update((s) => void (s.meetings.remind = v)),
          words: "reminder zoom teams meet",
        },
        meetingKey: {
          name: "Shortcut to record",
          hint: "Starts a recording like the last one, and ends it. In any app.",
          control: ({ settings: s, update, os }) => <HotkeyRecorder allowNone name="meeting" label="The shortcut to record" value={s.hotkeys.meeting} os={os} onChange={(v) => update((s) => void (s.hotkeys.meeting = v))} />,
          words: "hotkey shortcut key call",
        },
        quiet: {
          name: "Stop automatically",
          hint: "When nobody has spoken for this long.",
          control: ({ settings: s, update }) => (
            <Pick
              label="Stop automatically"
              value={String(s.meetings.quiet_minutes)}
              set={(v) => update((s) => void (s.meetings.quiet_minutes = Number(v)))}
              options={[...QUIET.map((n) => ({ value: String(n), name: `${n} minutes` })), { value: "0", name: "Never" }]}
            />
          ),
          words: "silence stop automatic end by itself",
        },
      },
    },
    {
      title: "Summaries",
      rows: {
        template: { name: "Meeting type", hint: "You can choose another one for each meeting.", control: () => <TemplateOf />, words: "template structure" },
        written: {
          name: "Language",
          title: "Language of the summaries",
          control: ({ settings: s, update }) => (
            <Pick
              label="Language of the summaries"
              value={s.meetings.record_language}
              set={(v) => update((s) => void (s.meetings.record_language = v))}
              options={[{ value: "", name: "Same as the meeting" }, ...LANGUAGES.filter((l) => l.code !== "auto").map((l) => ({ value: l.name, name: l.name }))]}
            />
          ),
          words: "language translate summary",
          options: LANGUAGES.map((l) => l.name),
        },
        check: {
          name: "Double-check summaries",
          hint: "Finds what is wrong or missing. Takes a little longer, and about twice as many tokens.",
          on: ({ settings: s }) => s.meetings.check,
          turn: ({ update }, v) => update((s) => void (s.meetings.check = v)),
          words: "second look verify check",
        },
      },
    },
    {
      title: "Storage",
      rows: {
        keep: {
          name: "Keep recordings",
          hint: `Only on this ${computer}. The transcript always stays.`,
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
          hint: "Every meeting as a Markdown file, for Obsidian and other apps. It follows what you change here, until you change the file itself.",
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
  rare: [
    {
      rows: {
        always: {
          name: "Wishes for every summary",
          below: ({ settings: s, update }) => (
            <div className="writes-in">
              <Area minRows={2} value={s.meetings.instructions} placeholder="Keep it short. Always name the customer." aria-label="Wishes for every summary" onChange={(e) => update((s) => void (s.meetings.instructions = e.target.value))} />
            </div>
          ),
          words: "instructions prompt wishes always",
        },
        templates: {
          name: "Your own meeting types",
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
};
