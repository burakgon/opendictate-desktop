import { useEffect, useState } from "react";
import { HotkeyRecorder } from "../../components/HotkeyRecorder";
import { ModelLine } from "../../components/ModelPicker";
import { Area, Button, Check, Heading, Link, Notice, Select, Setting, Text } from "../../components/ui";
import { api, errorText, meetings, type Template } from "../../lib/api";
import { LANGUAGES } from "../../lib/catalog";
import { useNav } from "../../lib/nav";
import { computer, isMac } from "../../lib/platform";
import { useStore } from "../../lib/store";

const RECORD_LANGUAGES = LANGUAGES.filter((l) => l.code !== "auto").map((l) => ({ value: l.name, label: l.name }));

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
      <Setting name="Calls">
        <Notice action={<Button onClick={() => api.openPrivacySettings("system_audio")}>Open System Settings</Button>}>
          OpenDictate may not hear what this Mac plays. Allow it under Screen & System Audio Recording.
        </Notice>
      </Setting>
    );
  if (state === "unsupported")
    return (
      <Setting name="Calls">
        <span className="py-1 text-amber">
          {isMac ? "Recording calls needs macOS 14.4 or later. Meetings in the room can be recorded." : "Recording calls needs parec, from the package pulseaudio-utils. Meetings in the room can be recorded without it."}
        </span>
      </Setting>
    );
  return null;
}

export function MeetingSettings() {
  const { settings, update, system } = useStore();
  const { go } = useNav();
  const [templates, setTemplates] = useState<Template[]>([]);
  const m = settings.meetings;
  const os = system?.environment.os;
  const own = JSON.stringify(m.templates);
  useEffect(() => {
    // Saved a moment after they were changed.
    const id = window.setTimeout(() => meetings.templates().then(setTemplates), 600);
    if (!templates.length) meetings.templates().then(setTemplates);
    return () => window.clearTimeout(id);
  }, [own]);

  return (
    <>
      <Hearing />
      <Setting name="Your name" hint="How you appear in transcripts and summaries.">
        <Text className="!w-72" value={m.my_name} aria-label="Your name" onChange={(e) => update((s) => void (s.meetings.my_name = e.target.value))} />
      </Setting>
      <Setting name="Shortcut" hint={settings.hotkeys.meeting ? "Starts a recording like the last one, and ends it." : undefined}>
        <HotkeyRecorder allowNone value={settings.hotkeys.meeting} os={os} onChange={(v) => update((s) => void (s.hotkeys.meeting = v))} />
      </Setting>
      {isMac && (
        <Setting name="Reminder">
          <Check checked={m.remind} onChange={(v) => update((s) => void (s.meetings.remind = v))} hint="Only looks at which app uses the microphone, not at what is said.">
            Ask whether to record when a call begins
          </Check>
        </Setting>
      )}
      <Setting name="End by itself">
        <Select
          label="End by itself"
          className="w-72"
          value={String(m.quiet_minutes)}
          onChange={(v) => update((s) => void (s.meetings.quiet_minutes = Number(v)))}
          options={[5, 10, 15, 30, 60].map((n) => ({ value: String(n), label: `After ${n} minutes without a word` })).concat({ value: "0", label: "Never" })}
        />
      </Setting>

      <Heading className="mb-1 mt-8">Transcript</Heading>
      <Setting name="Language">
        <Select
          label="Language that is spoken"
          className="w-72"
          value={m.language || "auto"}
          onChange={(v) => update((s) => void (s.meetings.language = v))}
          options={LANGUAGES.map((l) => ({ value: l.code, label: l.code === "auto" ? "Whatever is spoken" : l.name }))}
        />
      </Setting>
      <Setting name="Written down by">
        <ModelLine job="meeting_speech" value={m.stt} />
      </Setting>
      <Setting name="Names and terms">
        <Link onClick={() => go({ page: "settings", tab: "dictation" })}>The same as for dictation</Link>
      </Setting>
      <Setting name="Keep the sound" hint={`It stays on this ${computer}. Without it, you can’t listen to a passage again.`}>
        <Select
          label="Keep the sound"
          className="w-72"
          value={m.keep_audio_days === null ? "forever" : String(m.keep_audio_days)}
          onChange={(v) => update((s) => void (s.meetings.keep_audio_days = v === "forever" ? null : Number(v)))}
          options={[
            { value: "0", label: "Until it is written down" },
            { value: "7", label: "For a week" },
            { value: "30", label: "For 30 days" },
            { value: "90", label: "For 90 days" },
            { value: "forever", label: "Until I delete it" },
          ]}
        />
      </Setting>

      <Heading className="mb-1 mt-8">Summary</Heading>
      <Setting name="Written in">
        <Select
          label="Language of the summary"
          className="w-72"
          value={m.record_language}
          onChange={(v) => update((s) => void (s.meetings.record_language = v))}
          options={[{ value: "", label: "The language of the meeting" }, ...RECORD_LANGUAGES]}
        />
      </Setting>
      <Setting name="Template" hint="You can choose another one for each meeting.">
        <Select label="Template" className="w-72" value={m.template} onChange={(v) => update((s) => void (s.meetings.template = v))} options={templates.map((t) => ({ value: t.id, label: t.name || "Untitled" }))} />
      </Setting>
      <Setting name="Your own templates" hint={m.templates.length ? undefined : "For meetings that need a structure of their own: say which topics there should be, and what matters."}>
        <div className="flex w-full flex-col items-start gap-3">
          {m.templates.map((t, i) => (
            <div key={t.id} className="w-full">
              <div className="mb-2 flex items-center gap-3">
                <Text className="!w-72" value={t.name} placeholder="Name" aria-label="Name" onChange={(e) => update((s) => void (s.meetings.templates[i].name = e.target.value))} />
                <Link
                  onClick={() =>
                    update((s) => {
                      const [gone] = s.meetings.templates.splice(i, 1);
                      if (s.meetings.template === gone.id) s.meetings.template = "auto";
                    })
                  }
                >
                  Remove
                </Link>
              </div>
              <Area
                minRows={3}
                value={t.prompt}
                aria-label="What it should look like"
                placeholder="A project review. One topic per project: progress, risks, budget. Quote what the client said."
                onChange={(e) => update((s) => void (s.meetings.templates[i].prompt = e.target.value))}
              />
            </div>
          ))}
          <Button onClick={() => update((s) => void s.meetings.templates.push({ id: `own-${Date.now().toString(36)}`, name: "", prompt: "" }))}>Add</Button>
        </div>
      </Setting>
      <Setting name="Always" hint="For every summary.">
        <Area minRows={2} value={m.instructions} aria-label="Wishes for every summary" placeholder="Keep it short. Always name the customer." onChange={(e) => update((s) => void (s.meetings.instructions = e.target.value))} />
      </Setting>
      <Setting name="Second look">
        <Check checked={m.check} onChange={(v) => update((s) => void (s.meetings.check = v))} hint="Finds what is wrong or missing. Takes a little longer and about twice as many tokens.">
          Check every summary against what was said
        </Check>
      </Setting>
      <Setting name="Save a copy" hint="As a Markdown file for each meeting, for Obsidian and the like. It follows what you change here, until you change the file itself.">
        {m.folder ? (
          <>
            <span className="selectable max-w-[44ch] truncate" title={m.folder}>
              {m.folder}
            </span>
            <Button onClick={() => pick(m.folder, update)}>Change</Button>
            <Link onClick={() => update((s) => void (s.meetings.folder = ""))}>Don’t save</Link>
          </>
        ) : (
          <Button onClick={() => pick("", update)}>Choose a folder…</Button>
        )}
      </Setting>
      <Setting name="Written by">
        <ModelLine job="meeting_text" value={m.llm} />
      </Setting>
    </>
  );
}

async function pick(from: string, update: ReturnType<typeof useStore>["update"]) {
  try {
    const folder = await api.pickFolder(from);
    if (folder) update((s) => void (s.meetings.folder = folder));
  } catch (e) {
    console.error(errorText(e));
  }
}
