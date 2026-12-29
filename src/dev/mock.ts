// Stands in for the backend when the window is opened in a browser (`npm run dev`), so that the
// interface can be worked on without a microphone, keys or real meetings. Never part of a build.
//
//   http://localhost:1420/?scene=empty       before the first meeting
//   http://localhost:1420/?scene=welcome     the first start
//   http://localhost:1420/?scene=talks&many  dictates every day, and has never recorded a meeting
//   http://localhost:1420/?scene=trouble     what it looks like when things go wrong
//   http://localhost:1420/?scene=nobody      without a model that writes
//   http://localhost:1420/?local             with a speech model on this computer
//   http://localhost:1420/?many              with hundreds of dictations and dozens of meetings
//   http://localhost:1420/?os=linux#models   another system, another page

import { emit } from "@tauri-apps/api/event";
import { WEEK } from "./said";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import type { AppAbout, Brief, ChatGpt, HistoryEntry, Line, Local, LocalModel, LocalTask, Meeting, ModelRef, Now, Person, ProviderInfo, Settings, Status, Summary, SystemStatus, Template, Update } from "../lib/api";
import { ask } from "./ask";
import demo from "./demo.json";
import { TONGUES } from "./tongues";
import { tell as desk, type Lands } from "./desk";
import { murmur } from "../strip/shown";
import calendar from "./apps/calendar.png";
import mail from "./apps/mail.png";
import messages from "./apps/messages.png";
import notes from "./apps/notes.png";
import safari from "./apps/safari.png";

const query = new URLSearchParams(window.location.search);
// A computer whose graphics card can't be used.
if (query.has("nogl")) {
  const get = HTMLCanvasElement.prototype.getContext;
  HTMLCanvasElement.prototype.getContext = function (this: HTMLCanvasElement, kind: string, ...more: unknown[]) {
    return kind.startsWith("webgl") ? null : (get as (...a: unknown[]) => unknown).call(this, kind, ...more);
  } as typeof get;
}
const scene = query.get("scene") ?? "";
const os = (query.get("os") ?? (/Mac/.test(navigator.platform) ? "macos" : "linux")) as SystemStatus["environment"]["os"];
const MINUTE = 60_000;
const HOUR = 60 * MINUTE;

/** The demo meeting took place on this day, so it is always that afternoon. */
const NOW = Date.parse("2025-12-15T15:24:00");
const real = Date.now.bind(Date);
const begun = real();
Date.now = () => NOW + real() - begun;

const lines: Line[] = (demo.lines as [number, number, number, string][]).map(([start, end, speaker, text]) => ({ start, end, speaker, text }));
const NAMES = ["Tom", "Kate", "Nora", "Arjun", "Priya"];

function speakers(of: Line[], named = NAMES): Person[] {
  return NAMES.map((_, id) => ({
    id,
    label: named[id] || `Speaker ${id}`,
    known: !!named[id],
    me: id === 0,
    secs: of.filter((l) => l.speaker === id).reduce((n, l) => n + l.end - l.start, 0),
  })).filter((p) => p.secs > 0);
}

const headings = { decisions: "Decisions", actions: "To do", questions: "Still open", notes: "Notes", transcript: "Transcript" };

function meeting(over: Partial<Meeting>): Meeting {
  return {
    id: "demo",
    started: NOW - 84 * MINUTE,
    secs: 302,
    kind: "computer",
    call: true,
    company: false,
    state: "ready",
    trouble: null,
    title: "Outage, Pro price, support hire, Lisbon",
    titled: false,
    notes: "",
    template: "auto",
    wishes: "",
    summary: null,
    edited: false,
    asked: [],
    people: [],
    file: null,
    lines: [],
    speakers: [],
    me: "Tom",
    written: 302,
    levels: "",
    sound: true,
    work: null,
    headings,
    ...over,
  };
}

const short = (overview: string, tasks: [task: string, owner: string | null][] = []): Summary => ({
  ...(demo.summary as Summary),
  overview,
  decisions: [],
  topics: [],
  questions: [],
  actions: tasks.map(([task, owner]) => ({ task, owner, due: null, due_date: null, refs: [], done: false })),
});

const all: Meeting[] =
  scene === "empty" || scene === "welcome" || scene === "talks"
    ? []
    : [
        meeting({ summary: { ...(demo.summary as Summary), written: NOW - 80 * MINUTE }, lines, speakers: speakers(lines), notes: "Ask about the credit for Hanson!\nLisbon: who?" }),
        meeting({
          id: "lena",
          started: NOW - 5 * HOUR,
          secs: 41 * 60,
          title: "Interview with Lena for the support role",
          people: ["Lena", "Priya", "Me"],
          summary: short(
            "Lena has done customer support for four years, most recently for a payroll product, and would like to work with fewer, larger customers. Speaks German and French, asks for 52,000 and can start on 2 February.",
            [["Tell Lena by Tuesday how it goes on", "Priya"]],
          ),
        }),
        meeting({
          id: "hanson",
          call: false,
          started: NOW - 3 * 24 * HOUR - 2 * HOUR,
          secs: 68 * 60,
          title: "Visit from Hanson Logistics",
          people: ["Mr Hanson", "Ines", "Kate", "Me"],
          summary: short("Hanson wants to connect the warehouse in Rotterdam by April and needs an import from their old system for that. The outage came up; a credit would settle it. They renew in January if the import works.", [
            ["Send the format for the import", "Me"],
            ["Name a contact for Rotterdam", "Me"],
            ["Offer a date for the training", "Kate"],
          ]),
        }),
        meeting({
          id: "arjun",
          started: NOW - 4 * 24 * HOUR + HOUR,
          secs: 27 * 60,
          title: "One-on-one with Arjun",
          people: ["Arjun", "Me"],
          summary: short("The migration takes longer than planned but is going well. Arjun wants to hand over on-call duty for two weeks so that it can be finished before the end of January.", [["Ask Nora about on-call duty", "Me"]]),
        }),
        meeting({
          id: "talk",
          kind: "file",
          call: false,
          started: NOW - 11 * 24 * HOUR,
          secs: 54 * 60,
          title: "Talk: how small teams run databases",
          people: ["Dr Ito"],
          summary: short("Most outages in small teams come from routine work done at the wrong time, not from hardware. The talk goes through five of them and shows how to rehearse a restore in under an hour."),
        }),
      ];

if (scene === "nobody") all.unshift(meeting({ id: "n1", started: NOW - 30 * MINUTE, secs: 2610, title: "", state: "ready", lines, speakers: speakers(lines, ["Tom"]), summary: null }));
if (scene === "trouble") {
  all.unshift(
    meeting({ id: "t1", started: NOW - 20 * MINUTE, secs: 2210, title: "", state: "failed", summary: null, trouble: { text: "OpenRouter didn’t accept the key.", fix: "models" }, written: 0 }),
    meeting({ id: "t2", started: NOW - 50 * MINUTE, secs: 1310, title: "", state: "ready", lines, speakers: speakers(lines, ["Tom"]), trouble: { text: "Your ChatGPT plan has reached its limit until 17:40.", fix: "usage" } }),
    meeting({ id: "t3", started: NOW - 70 * MINUTE, secs: 2610, title: "", state: "transcribing", lines: lines.slice(0, 20), speakers: speakers(lines.slice(0, 20), ["Tom"]), written: 1180, work: { doing: "transcribing", done: 0.45, hitch: null } }),
    meeting({ id: "t4", started: NOW - 75 * MINUTE, secs: 2610, title: "", state: "summarizing", lines, speakers: speakers(lines, ["Tom"]), work: { doing: "checking", done: null, hitch: null } }),
    meeting({
      id: "t5",
      started: NOW - 76 * MINUTE,
      secs: 2610,
      title: "",
      state: "transcribing",
      written: 0,
      work: { doing: "transcribing", done: 0, hitch: { text: "There is no connection to the internet.", fix: null } },
    }),
    meeting({ id: "t6", kind: "file", started: NOW - 90 * MINUTE, secs: 0, title: "Weekly", state: "transcribing", written: 0, sound: false }),
    meeting({
      id: "t7",
      kind: "file",
      started: NOW - 95 * MINUTE,
      secs: 0,
      title: "Interview",
      state: "failed",
      written: 0,
      sound: false,
      trouble: { text: "OpenDictate was closed before it had read the whole file, and now the file isn’t where it was. Open it again.", fix: null },
    }),
    // Somebody talks for minutes, and the model named no passage for three statements.
    meeting({
      id: "t8",
      started: NOW - 100 * MINUTE,
      lines: lines.map((l, i) => (i < 30 ? { ...l, speaker: 3 } : l)),
      speakers: speakers(lines),
      summary: {
        ...(demo.summary as Summary),
        decisions: (demo.summary as Summary).decisions.map((d, i) => (i < 2 ? { ...d, refs: [], origin: i ? "unknown" : "notes" } : d)),
        actions: (demo.summary as Summary).actions.map((a, i) => (i === 0 ? { ...a, refs: [], origin: "unknown" } : a)),
      },
    }),
  );
}

const templates: Template[] = Object.entries({ auto: "Automatic", team: "Team meeting", one_on_one: "One-on-one", standup: "Stand-up", client: "Client or sales call", interview: "Job interview", research: "User interview", lecture: "Talk or lecture", brainstorm: "Brainstorming" }).map(([id, name]) => ({ id, name, prompt: "" }));

const provider = (id: ProviderInfo["id"], name: string, stt: ProviderInfo["stt"], base_url: string, key_url: string, key_hint: string): ProviderInfo => ({
  id,
  name,
  base_url,
  stt,
  llm: id !== "local",
  key_url,
  key_hint,
  needs_key: !["custom", "chatgpt", "local"].includes(id),
});
const providers: ProviderInfo[] = [
  provider("local", "This computer", "local", "", "", ""),
  provider("openrouter", "OpenRouter", "open_router_json", "https://openrouter.ai/api/v1", "https://openrouter.ai/keys", "sk-or-v1-..."),
  provider("openai", "OpenAI", "multipart", "https://api.openai.com/v1", "https://platform.openai.com/api-keys", "sk-..."),
  provider("groq", "Groq", "multipart", "https://api.groq.com/openai/v1", "https://console.groq.com/keys", "gsk_..."),
  provider("mistral", "Mistral", "multipart", "https://api.mistral.ai/v1", "https://console.mistral.ai/api-keys", ""),
  provider("gemini", "Google Gemini", "none", "", "https://aistudio.google.com/apikey", "AIza..."),
  provider("anthropic", "Anthropic", "none", "", "https://console.anthropic.com/settings/keys", "sk-ant-..."),
  provider("chatgpt", "ChatGPT", "none", "", "", ""),
  provider("custom", "Custom (OpenAI-compatible)", "multipart", "http://localhost:8000/v1", "", "optional"),
];

const or = (model: string) => ({ provider: "openrouter" as const, model });
let settings: Settings = {
  version: 4,
  onboarded: scene !== "welcome",
  providers: Object.fromEntries(providers.map((p) => [p.id, { api_key: p.id === "openrouter" && scene !== "welcome" ? "sk-or-v1-made-up" : "", base_url: "" }])) as Settings["providers"],
  dictation: {
    stt: or("openai/gpt-transcribe"),
    language: "auto",
    vocabulary: "Hanson Logistics, Arjun",
    polish: true,
    polish_model: { provider: "chatgpt", model: "gpt-6-luna" },
    polish_reasoning: "off",
    polish_prompt: "",
    replacements: [{ from: "my address", to: "12 Harbour Street, Melbourne" }],
    trailing_space: true,
    live: true,
    live_online: false,
    tones: [
      { where: "mail", tone: "proper" },
      { where: "chat", tone: "relaxed" },
      { where: "else", tone: "natural" },
    ],
    learns: true,
    learned: scene === "empty" || scene === "welcome" ? [] : [{ word: "Arjun", was: "are June" }],
    keep_sound_days: 7,
  },
  command: {
    enabled: true,
    llm: { provider: "chatgpt", model: "gpt-6-luna" },
    reasoning: "off",
    trigger_word: "",
    selection_method: "copy",
    prompt_selection: "",
    prompt_generate: "",
    temperature: 0.3,
    quick_actions: [
      { id: "fix", name: "Fix spelling", prompt: "Correct spelling, grammar and punctuation. Change nothing else.", icon: "" },
      { id: "shorter", name: "Shorter", prompt: "Say the same in half as many words.", icon: "" },
      { id: "english", name: "To English", prompt: "Translate it into natural English.", icon: "" },
    ],
  },
  hotkeys: {
    backend: "auto",
    dictate: os === "macos" ? "RightSuper" : "RightCtrl",
    dictate_mode: "hybrid",
    command: os === "macos" ? "RightSuper" : "RightCtrl",
    command_mode: "hybrid",
    hold_threshold_ms: 350,
    escape_cancels: true,
    meeting: "",
  },
  meetings: {
    stt: or("microsoft/mai-transcribe-2.5"),
    llm: { provider: "chatgpt", model: "gpt-6.2-sol" },
    reasoning: "medium",
    language: "",
    record_language: "",
    my_name: "Tom",
    template: "auto",
    templates: [],
    instructions: "",
    check: true,
    keep_audio_days: 30,
    quiet_minutes: 15,
    folder: "",
    remind: true,
  },
  audio: { input_device: "", sounds: true, sound_volume: 0.5, max_seconds: 300, trim_silence: true, playing: "left_out", playing_offered: true },
  output: { method: "paste", paste_shortcut: "auto", restore_clipboard: true },
  general: { show_overlay: true, overlay_position: "bottom", show_tray_icon: true, history_enabled: true, history_limit: 500, start_hidden: false, theme: "system", check_updates: true },
};
const first = structuredClone(settings);
/** Whether the computer can be heard: `?hears=undetermined`. */
let hears = query.get("hears") ?? (scene === "trouble" ? "denied" : "granted");
if (scene === "nobody") settings.dictation.polish_model = settings.command.llm = settings.meetings.llm = { provider: "", model: "" };

let chatgpt: ChatGpt = {
  access: scene === "welcome" || scene === "trouble" ? "signed_out" : "ready",
  email: "tom@example.com",
  known: true,
  others: [{ id: "oaiapp_1", email: "tom@home.example" }],
  signing_in: false,
  welcomed: true,
  unsaved: scene === "trouble",
};

const system: SystemStatus = {
  version: "0.6.1",
  environment: {
    os,
    session_type: "wayland",
    desktop: "KDE",
    input_access: scene !== "trouble",
    uinput_access: scene !== "trouble",
    relogin_required: false,
    layer_shell: true,
    overlay_available: true,
    accessibility: scene !== "trouble" && scene !== "welcome",
    microphone: "granted",
  },
  hotkeys: { backend: os === "linux" ? "evdev" : "native", ok: true, message: os === "linux" ? "Reading the keyboard directly" : "", portal_triggers: [] },
  injection_ok: scene !== "trouble",
  injection_error: null,
};

const said = (id: number, ago: number, text: string, app: string, over: Partial<HistoryEntry> = {}): HistoryEntry => ({
  id,
  ts: NOW - ago,
  kind: "dictation",
  text,
  transcript: text,
  selection: null,
  audio_secs: text.length / 14,
  latency_ms: 640 + (id % 5) * 130,
  stt_model: "openai/gpt-transcribe",
  llm_model: "gpt-6-luna",
  words: text.split(" ").length,
  inserted: true,
  app,
  // After a week the sound is gone.
  sound: ago < 5 * 24 * HOUR,
  ...over,
});
// ?update=looking|found|fetching|ready|installing|trouble|failed|package|asks|moved|news
const state = query.get("update");
const step = state === "failed" ? "ready" : (["looking", "found", "fetching", "ready", "installing"] as const).find((s) => s === state);
const next = step || state === "package" || state === "asks";
let newer: Update = {
  step: step ?? (next ? "found" : "current"),
  way: state === "package" ? "package" : state === "moved" ? "moved" : "itself",
  quiet: state !== "package" && state !== "asks" && state !== "failed",
  version: next ? "0.7.0" : null,
  notes: next ? "### New\n- The strip shows how long you have been talking, when you talk for more than a minute.\n\n### Fixed\n- *Search* finds meetings again that have no title." : null,
  share: state === "fetching" ? 0.42 : 0,
  asked: false,
  checked: NOW - 2.4 * 3600_000,
  trouble: state === "trouble" ? "GitHub can’t be reached." : state === "failed" ? "Windows didn’t let the new version be installed." : null,
  news: state === "news",
  since: state === "news" ? "0.5.3" : null,
};
const tellUpdate = (change: Partial<Update>) => {
  newer = { ...newer, version: change.step === "fetching" ? "0.7.0" : newer.version, ...change };
  emit("od://update", newer);
};

let history: HistoryEntry[] =
  scene === "empty" || scene === "welcome"
    ? []
    : WEEK.map((w, i) => said(WEEK.length - i, NOW - Date.parse(w.at), w.text, w.app, w.asked ? { kind: "command", transcript: w.asked, selection: w.of } : { transcript: w.as ?? w.text }));

if (query.has("many")) {
  const parts = lines.map((l) => l.text);
  for (let i = 0; i < 240; i++) {
    const text = parts.slice(i % 40, (i % 40) + 1 + ((i * 7) % 9)).join(" ");
    history.push(said(-1 - i, (5 * 24 + 7 * i) * HOUR, text, ["Mail", "Messages", "Notes", "Calendar", "Safari"][i % 5], i % 6 ? { transcript: text.toLowerCase() } : {}));
  }
  for (let i = 0; all.length && i < 40; i++) all.push({ ...all[1 + (i % 4)], id: `more${i}`, started: NOW - (12 + 2 * i) * 24 * HOUR });
}

const listed = (m: Meeting): Brief => ({
  id: m.id,
  started: m.started,
  secs: m.secs,
  kind: m.kind,
  state: m.state,
  title: m.title,
  part: m.state === "transcribing" && m.kind === "file" && m.secs ? m.written / m.secs : undefined,
  people: m.people.length ? m.people : m.speakers.filter((s) => s.known && !s.me).map((s) => s.label).concat(m.speakers.some((s) => s.me) ? ["Me"] : []),
  overview: m.summary?.overview ?? "",
  open: m.summary?.actions.filter((a) => !a.done).length ?? 0,
  trouble: !!m.trouble,
  ...print(m),
});

/** Who speaks and how loud it is, in as many signs as the backend sends for the list. */
function print(m: Meeting): Pick<Brief, "voices" | "levels"> {
  const N = 58;
  if (m.lines.length) {
    const colour = new Map(m.speakers.filter((s) => !s.me).map((s, i) => [s.id, String(1 + (i % 8))]));
    const at = (t: number) => m.lines.find((l) => l.start <= t && l.end >= t);
    const signs = Array.from({ length: N }, (_, i) => at(((i + 0.5) / N) * m.secs)?.speaker);
    return { voices: signs.map((who) => (who === undefined || who === null ? "." : (colour.get(who) ?? "0"))).join(""), levels: "" };
  }
  if (!m.secs || !m.people.length) return { voices: "", levels: "" };
  // Nobody has written these down: one after the other, for a while each.
  let [who, roll] = [0, (m.started / 1000) % 9973];
  const next = () => (roll = (roll * 16807) % 2147483647) / 2147483647;
  const voices = Array.from({ length: N }, () => {
    if (next() < 0.3) who = Math.floor(next() * m.people.length);
    return next() < 0.08 ? "." : String(m.people.includes("Me") ? who : who + 1);
  });
  return { voices: voices.join(""), levels: "" };
}

// Speech models on this computer. Downloads take a few seconds here.
const speech = (id: string, name: string, by: string, licence: string, mb: number, languages: number, state: LocalModel["state"] = "missing"): LocalModel => ({
  id,
  kind: "speech",
  name,
  by,
  licence,
  languages: ["en", "de", "fr", "es", "it", "pt", "nl", "pl", "tr", "sv", "da", "fi", "cs", "ro", "hu", "el", "bg", "uk", "ru", "ja", "zh", "ko"].concat(Array(99).fill("xx")).slice(0, languages),
  size: mb * 1e6,
  state,
  done: state === "here" ? mb * 1e6 : 0,
  tasks: [],
  secs: state === "here" ? 0.4 : null,
  problem: null,
});
const local: Local = {
  chip: { name: "Apple M5", strong: true },
  models: [
    speech("whisper-large-v3-turbo", "Whisper Large v3 Turbo", "OpenAI", "MIT", 620, 99, query.has("local") ? "here" : "missing"),
    speech("cohere-transcribe-2-nano", "Cohere Transcribe 2 Nano", "Cohere", "Apache 2.0", 386, 14),
    speech("parakeet-ultra", "Parakeet Ultra", "Moondream and NVIDIA", "CC BY 4.0", 550, 25),
    speech("whisper-small", "Whisper Small", "OpenAI", "Apache 2.0", 270, 99),
    speech("whisper-large-v3", "Whisper Large v3", "OpenAI", "Apache 2.0", 1160, 99),
    { ...speech("nemotron-3-diarization", "Nemotron 3 Diarization", "NVIDIA", "OpenMDW 1.1", 109, 0, query.has("local") ? "here" : "missing"), kind: "voices" },
  ],
};
if (query.has("local")) settings.dictation.stt = settings.meetings.stt = { provider: "local", model: "whisper-large-v3-turbo" };
const coming = new Map<string, number>();
const tellLocal = () => emit("od://local", structuredClone(local));
function fetchModel(id: string, tasks: LocalTask[]) {
  const m = local.models.find((x) => x.id === id)!;
  if (tasks.includes("meetings") && m.kind === "speech") fetchModel("nemotron-3-diarization", []);
  local.models.forEach((x) => (x.tasks = x.tasks.filter((t) => !tasks.includes(t))));
  const chosen = () => {
    const ref: ModelRef = { provider: "local", model: id };
    if (m.tasks.includes("dictation")) settings.dictation.stt = ref;
    if (m.tasks.includes("meetings")) settings.meetings.stt = ref;
    if (m.tasks.length) emit("od://chosen", [m.tasks, ref]);
    m.tasks = [];
  };
  m.tasks = [...m.tasks, ...tasks];
  if (m.state === "here") return chosen();
  if (coming.has(id)) return void tellLocal();
  Object.assign(m, { state: "coming", problem: null });
  coming.set(
    id,
    window.setInterval(() => {
      m.done = Math.min(m.size, m.done + 24e6);
      if (m.done === m.size) {
        window.clearInterval(coming.get(id));
        m.state = "trying";
        window.setTimeout(() => {
          coming.delete(id);
          if (scene === "trouble") Object.assign(m, { state: "missing", done: 0, problem: "The file didn’t arrive as it was sent. Try again." });
          else Object.assign(m, { state: "here", secs: 0.4 });
          chosen();
          tellLocal();
        }, 1500);
      }
      tellLocal();
    }, 250),
  );
  tellLocal();
}

let now: Now | null = null;
let clockwork = 0;
const changed = (id: string) => emit("od://meeting", id);
const find = (id: string) => {
  const m = all.find((x) => x.id === id);
  if (!m) throw { text: "This meeting doesn’t exist any more.", fix: null };
  return m;
};

function begin(room = false): string {
  const id = `live-${real()}`;
  const m = meeting({ id, call: false, started: Date.now(), secs: 0, state: "recording", title: "", written: 0, sound: false });
  all.unshift(m);
  now = { id, call: false, company: false, secs: Number(query.get("from") ?? 0), paused: false, muted: false, mic: 0, system: 0, problem: null };
  let phase = 0;
  let piece = now.secs ? now.secs - 1 : 12;
  clockwork = window.setInterval(() => {
    if (!now) return;
    // An app is seen in a call after a few seconds.
    if (!now.call && !room && now.secs > 1.5) {
      now.call = m.call = true;
      changed(id);
    }
    if (!now.paused) {
      now.secs += 0.083;
      phase += 0.45;
      const level = Math.max(0, Math.sin(phase * 0.31) * 0.5 + Math.sin(phase * 1.7) * 0.25 + Math.random() * 0.35);
      const mine = lines.find((l) => l.start <= now!.secs && l.end >= now!.secs)?.speaker === 0;
      now.mic = mine ? level : level * 0.1;
      now.system = mine ? 0 : level;
    }
    // In the app the first piece is written down after 45 seconds, and the next ones every two and
    // a half minutes.
    if (now.secs > piece) {
      piece += 14;
      m.lines = lines.filter((l) => l.end < now!.secs - 1);
      m.written = m.lines.length ? m.lines[m.lines.length - 1].end : 0;
      m.speakers = speakers(m.lines, ["Tom"]);
      changed(id);
    }
    m.secs = now.secs;
    emit("od://recording", { ...now });
  }, 83);
  emit("od://recording", { ...now });
  changed(id);
  return id;
}

async function finish(): Promise<string | null> {
  if (!now) return null;
  const m = find(now.id);
  window.clearInterval(clockwork);
  now = null;
  emit("od://recording", null);
  // Nobody records a whole meeting only to see what comes out of it: here it is the one that is there already.
  Object.assign(m, { lines, speakers: speakers(lines), secs: lines[lines.length - 1].end + 2, written: lines[lines.length - 1].end });
  summarize(m);
  return m.id;
}

function summarize(m: Meeting) {
  const steps: [number, () => void][] = [
    [0, () => Object.assign(m, { state: "summarizing", trouble: null, work: { doing: "writing", done: null, hitch: null } })],
    [2600, () => (m.work = { doing: "checking", done: null, hitch: null })],
    [5200, () => Object.assign(m, { state: "ready", work: null, sound: true, title: m.titled ? m.title : "The outage, and a new price", summary: { ...structuredClone(demo.summary as Summary), template: m.template && m.template !== "auto" ? m.template : "team" }, speakers: speakers(m.lines) })],
  ];
  for (const [after, f] of steps)
    window.setTimeout(() => {
      f();
      changed(m.id);
    }, after);
}

/** Silence, as long as the meeting. */
function silence(secs: number): ArrayBuffer {
  const rate = 3000;
  const n = Math.ceil(secs * rate);
  const v = new DataView(new ArrayBuffer(44 + n));
  const ascii = (at: number, s: string) => [...s].forEach((c, i) => v.setUint8(at + i, c.charCodeAt(0)));
  ascii(0, "RIFF");
  v.setUint32(4, 36 + n, true);
  ascii(8, "WAVEfmt ");
  v.setUint32(16, 16, true);
  v.setUint16(20, 1, true);
  v.setUint16(22, 1, true);
  v.setUint32(24, rate, true);
  v.setUint32(28, rate, true);
  v.setUint16(32, 1, true);
  v.setUint16(34, 8, true);
  ascii(36, "data");
  v.setUint32(40, n, true);
  new Uint8Array(v.buffer, 44).fill(128);
  return v.buffer;
}

const MODELS = {
  stt: [
    ["microsoft/mai-transcribe-2.5", "Microsoft: MAI Transcribe 2.5", "$0.10 per hour"],
    ["elevenlabs/scribe-v3", "ElevenLabs: Scribe v3", "$0.22 per hour"],
    ["deepgram/nova-3", "Deepgram: Nova 3", "$0.26 per hour"],
    ["openai/whisper-large-v3-turbo", "OpenAI: Whisper Large v3 Turbo", "$0.04 per hour"],
  ],
  llm: [
    ["anthropic/claude-sonnet-5.6", "Anthropic: Claude Sonnet 5.6", "$2 / $10 per M"],
    ["anthropic/claude-haiku-5.5", "Anthropic: Claude Haiku 5.5", "$0.10 / $0.50 per M"],
    ["google/gemini-4-hydrogen", "Google: Gemini 4 Hydrogen", "$1.50 / $7.50 per M"],
  ],
  chatgpt: [
    ["gpt-6.3-astra", "GPT-6.3 Astra", null],
    ["gpt-6.2-sol", "GPT-6.2 Sol", null],
    ["gpt-6-luna", "GPT-6 Luna", null],
  ],
} as Record<string, [string, string, string | null][]>;

/** A word where it stands on its own. */
const alone = (word: string) => new RegExp(`(?<![\\p{L}\\p{N}])${word.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}(?![\\p{L}\\p{N}])`, "gu");
const places = (m: Meeting, word: string) =>
  [...m.lines.map((l) => l.text), JSON.stringify(m.summary ?? "")].reduce((n, t) => n + (t.match(alone(word))?.length ?? 0), 0);

// Dictating: a click on the key in the window does what the key does. What is said is made up. After a bar comes what is
// typed for it, "-" for nothing.
const words = (text: string) =>
  text.split(" ").map((w) => {
    const [said, typed = said] = w.split("|");
    return { said, typed: typed === "-" ? "" : typed, tight: false };
  });
const typed = (w: { typed: string }[]) => w.map((x) => x.typed).filter(Boolean).join(" ");
const heardAs = (w: { said: string }[]) => w.map((x) => x.said).join(" ");
const SAID = ["uh|- i’ll|I’ll be about ten minutes late|late, but but|- please start without me|me.", "um|- can|Can you send me the the|- photos from lisbon|Lisbon before thursday|- no|- wait|- friday|Friday?"].map(words);
/** What is asked for, and what it makes of the text that is selected. */
const ASKED: [RegExp, string, string][] = [
  [/kindly request/, "make this shorter and friendlier", "Could you send me the ten rows today? Thank you!"],
  [/ten minutes late/, "make it friendlier", "I’m so sorry, I’ll be about ten minutes late. Please do start without me!"],
  [/photos from Lisbon/, "make it friendlier", "Could you send me the photos from Lisbon before Friday? I can’t wait to see them!"],
  [/ten rows today/, "translate this into spanish", "¿Podrías enviarme hoy las diez filas? ¡Gracias!"],
  [/For Friday we need/, "turn this into a list", "- The numbers from Arjun\n- Two tickets for Lisbon\n- A room for six people"],
  [/^$/, "write a short thank you note", "Thank you for the great work this week. Our customers have noticed it, too. Enjoy the weekend!"],
  [/./, "make this friendlier", ""],
];
let dictating: Status["mode"] | null = null;
let session = 0;
let turn = 0;
const status = (over: Partial<Status>): Status => ({ phase: "idle", mode: "dictate", message: null, preview: null, session, selection_chars: null, step: null, retryable: false, detail: null, about: "", act: null, hint: null, words: [], ...over });
let latest: Status | null = null;
const tell = (over: Partial<Status>, lands?: Lands) => {
  emit("od://status", (latest = status(over)));
  desk(latest, lands, settings.general.show_overlay ? (settings.general.overlay_position as "top" | "bottom") : null);
};
function quiet(phase: Status["phase"], message: string | null) {
  dictating = null;
  tell({ phase, message });
}
/** The text that is typed by this page itself, not by an OpenDictate that runs on this computer. */
let types = false;
const field = () => {
  const el = document.activeElement as HTMLElement | null;
  return el?.matches("textarea, input, [contenteditable]") ? el : null;
};
const chosen = () => {
  const el = field();
  if (el instanceof HTMLTextAreaElement || el instanceof HTMLInputElement) return el.value.slice(el.selectionStart ?? 0, el.selectionEnd ?? 0);
  return el ? (getSelection()?.toString() ?? "") : "";
};
/** Types it where the cursor is, and tells where that was. */
function lands(text: string, blue: boolean, done: () => void): Lands {
  const el = field();
  let from: [Node, number] | null = null;
  return {
    blue,
    to: () => {
      const r = getSelection()?.rangeCount && el?.isContentEditable ? getSelection()!.getRangeAt(0) : null;
      const at = r?.getClientRects()[0];
      if (at?.height) return at;
      const box = el?.getBoundingClientRect() ?? new DOMRect(innerWidth / 2, innerHeight / 2, 0, 20);
      return new DOMRect(box.left + (el?.isContentEditable ? 0 : 14), box.top + (el?.isContentEditable ? 0 : 10), 0, 22);
    },
    types: () => {
      const r = getSelection()?.rangeCount ? getSelection()!.getRangeAt(0) : null;
      const before = el?.isContentEditable && r ? el.textContent!.length - (r.toString().length + after(el, r)) : 0;
      types = true;
      if (el) document.execCommand("insertText", false, text);
      types = false;
      const node = el?.firstChild;
      if (el?.isContentEditable && node) from = [node, Math.min(before, node.textContent!.length)];
      done();
    },
    lines: () => {
      if (!from?.[0].isConnected) return [];
      const r = document.createRange();
      r.setStart(...from);
      r.setEnd(from[0], Math.min(from[1] + text.length, from[0].textContent!.length));
      return [...r.getClientRects()];
    },
  };
}
const after = (el: HTMLElement, r: Range) => {
  const rest = document.createRange();
  rest.selectNodeContents(el);
  rest.setStart(r.endContainer, r.endOffset);
  return rest.toString().length;
};
let ends = 0;
/** What is being said. */
let speaks = SAID[0];
/** It is understood word by word, a little after it was said. The last one can still turn out to be another. */
async function understands(mode: Status["mode"], me: number) {
  await wait(mode === "command" ? 1150 : 950);
  for (let i = 1; i <= speaks.length; i++) {
    if (session !== me || !dictating) return;
    tell({ phase: "recording", mode, live: speaks.slice(0, i).map((w) => w.said) });
    // Some come together, as in the app.
    await wait(i % 4 === 2 ? 60 : 200 + speaks[i - 1].said.length * 22);
  }
}
async function dictate(mode: Status["mode"]) {
  window.clearTimeout(ends);
  if (!dictating) {
    session++;
    dictating = mode;
    const about = mode === "command" ? chosen() : "";
    speaks = mode === "command" ? words(ASKED.find(([is]) => is.test(about))![1]) : SAID[turn++ % SAID.length];
    tell({ phase: "recording", mode: mode === "command" ? "pending" : mode });
    const me = session;
    if (mode === "command") window.setTimeout(() => dictating && session === me && tell({ phase: "recording", mode }), 350);
    if (settings.dictation.live) understands(mode, me);
    // Nobody forgets it here.
    ends = window.setTimeout(() => dictating && dictate(mode), 8000);
    return;
  }
  mode = dictating;
  dictating = null;
  const me = session;
  const command = mode === "command";
  const about = command ? chosen() : "";
  const [, , made] = ASKED.find(([is]) => is.test(about))!;
  const said_ = speaks;
  const text = command ? made || `${about.replace(/[.!]\s*$/, "")}. Thank you so much!` : typed(said_);
  tell({ phase: "processing", mode, step: "transcribing" });
  await wait(650);
  if (session !== me) return;
  tell({ phase: "processing", mode, step: command ? "thinking" : "polishing", words: said_, selection_chars: command ? about.length : null });
  await wait(command ? 1500 : 1100);
  if (session !== me) return;
  const { os, accessibility, uinput_access } = system.environment;
  // Without a place to write there is nothing it could be typed into. It is copied.
  const inserted = !!field() && (os === "macos" ? accessibility : os !== "linux" || uinput_access);
  const kept = () => {
    history = [said(200 + session, 0, text, "OpenDictate", { ts: Date.now(), kind: command ? "command" : "dictation", transcript: heardAs(said_), selection: about || null, words: text.split(" ").length, inserted }), ...history];
    emit("od://history", history[0]);
  };
  tell({ phase: "processing", mode, step: "inserting", words: said_ }, inserted ? lands(text, command, kept) : undefined);
  if (!inserted) kept();
  tell({ phase: "done", mode, preview: text, message: inserted ? "Inserted" : "Copied to clipboard" });
  await wait(1400);
  if (session === me && !dictating) tell({ phase: "idle" });
}

// Whoever has OpenDictate on this computer can use it here as well: what it types is what was said.
let came = "";
let instead = "";
let quietly = 0;
/** What the field had in it, and what was selected in it, before something was typed. */
let was = "";
let marked = "";
const writes = (el: EventTarget | null): el is HTMLElement => el instanceof HTMLElement && el.isContentEditable;
document.addEventListener("focusin", (e) => writes(e.target) && (was = e.target.textContent ?? ""));
document.addEventListener("selectionchange", () => writes(document.activeElement) && (marked = getSelection()?.toString() ?? ""));
document.addEventListener("input", (e) => {
  if (!writes(e.target)) return;
  const now = e.target.textContent ?? "";
  const [old, gone] = [was, marked];
  was = now;
  marked = "";
  if (types) return;
  let from = 0;
  let to = 0;
  while (from < old.length && old[from] === now[from]) from++;
  if (gone) from = Math.min(from, Math.max(0, old.indexOf(gone)));
  while (to < old.length - from - gone.length && old[old.length - 1 - to] === now[now.length - 1 - to]) to++;
  const text = now.slice(from, now.length - to);
  // A letter is typed by hand.
  if (!came && text.length < 6) return;
  if (!came) instead = gone;
  came += text;
  window.clearTimeout(quietly);
  quietly = window.setTimeout(() => {
    history = [said(1000 + ++turn, 0, came.trim(), "OpenDictate", { ts: Date.now(), kind: instead ? "command" : "dictation", transcript: instead ? "What you asked for" : came.trim(), selection: instead || null, words: came.trim().split(/\s+/).length }), ...history];
    came = "";
    emit("od://history", history[0]);
  }, 350);
});

const wait = (ms: number) => new Promise((done) => window.setTimeout(done, ms));
let test = 0;

const OTHERWISE: [RegExp, string][] = [
  [/^Running/, "I’m running"],
  [/\bthere is\b/gi, "there’s"],
  [/\bwould be enough\b/, "is enough"],
  [/, please/, ". Please"],
  [/\bCould you\b/, "Can you"],
  [/!(?=\s|$)/, "."],
  [/;/, ","],
];
let took: HistoryEntry | null = null;
/** What was deleted, and how many days it stays. */
const gone: { m: Meeting; days: number }[] = all.length ? [{ m: meeting({ id: "gone1", title: "Test of the new microphone", started: NOW - 6 * 24 * HOUR, secs: 95, people: ["Me"], call: false }), days: 25 }] : [];

/** Files are read one after the other. */
const queue: Meeting[] = [];
const NAMED: [string, string][] = [
  ["Podcast, episode 12", "Two bakers talk about why good bread needs time, how they found their first customers, and what they would do differently today."],
  ["Lecture on the history of maps", "Why early maps put the east at the top, how sailors changed that, and what a map leaves out on purpose."],
  ["Call with the landlord", "The heating is repaired on Thursday morning. The rent stays the same until the end of next year."],
  ["Panel on working from home", "Four companies tell what they kept and what they gave up. All of them meet in person at least once a month."],
];
let taken = 0;
function takeIn(names: string[]): string[] {
  const fresh = names.map((name, i) => meeting({ id: `file-${real()}-${i}`, kind: "file", call: false, started: Date.now() - i, secs: 0, title: name.replace(/\.[^.]+$/, ""), state: "transcribing", written: 0, people: [], sound: true }));
  all.unshift(...fresh);
  const idle = !queue.length;
  queue.push(...fresh);
  changed("");
  if (idle) void reads();
  return fresh.map((m) => m.id);
}
async function reads() {
  while (queue.length) {
    const m = queue[0];
    await wait(500);
    m.secs = 900 + ((taken * 1337) % 2400);
    for (let i = 1; i <= 24 && all.includes(m); i++) {
      m.written = (m.secs * i) / 24;
      changed(m.id);
      await wait(130);
    }
    m.state = "summarizing";
    changed(m.id);
    await wait(1100);
    const [title, overview] = NAMED[taken++ % NAMED.length];
    Object.assign(m, { state: "ready", title, people: ["Ada", "Ben"], summary: short(overview) });
    queue.shift();
    changed(m.id);
  }
}

const APPS: Record<string, AppAbout> = Object.fromEntries(
  ([["Mail", mail, "mail"], ["Messages", messages, "chat"], ["Notes", notes, "other"], ["Calendar", calendar, "other"], ["Safari", safari, "other"], ["OpenDictate", null, "other"]] as [string, string | null, AppAbout["kind"]][]).map(([id, icon, kind]) => [id, { id, name: id, icon, kind }]),
);
/** Somebody who can't be understood. */
function hum(secs: number): ArrayBuffer {
  const n = Math.round(secs * 16_000);
  const v = new DataView(new ArrayBuffer(44 + n * 2));
  const text = (at: number, t: string) => [...t].forEach((c, i) => v.setUint8(at + i, c.charCodeAt(0)));
  text(0, "RIFF"), v.setUint32(4, 36 + n * 2, true), text(8, "WAVEfmt "), v.setUint32(16, 16, true), v.setUint16(20, 1, true), v.setUint16(22, 1, true);
  v.setUint32(24, 16_000, true), v.setUint32(28, 32_000, true), v.setUint16(32, 2, true), v.setUint16(34, 16, true), text(36, "data"), v.setUint32(40, n * 2, true);
  for (let i = 0; i < n; i++) v.setInt16(44 + i * 2, Math.sin(i * 0.05) * 900 * murmur(i / 16_000).level, true);
  return v.buffer as ArrayBuffer;
}

// eslint-disable-next-line @typescript-eslint/no-explicit-any
const commands: Record<string, (a: any) => unknown> = {
  get_settings: () => settings,
  save_settings: (a) => {
    settings = a.settings;
    emit("od://settings", settings);
  },
  reset_settings: () => {
    settings = { ...structuredClone(first), providers: settings.providers };
    emit("od://settings", settings);
    return settings;
  },
  default_settings: () => first,
  default_prompts: () => ({ polish: "You turn dictated speech into clean, written text.", selection: "You edit text on the user’s instruction.", generate: "You write text on the user’s instruction." }),
  providers_info: () => providers,
  local_models: () => local,
  local_fetch: (a) => fetchModel(a.id, a.tasks),
  local_stop: (a) => {
    window.clearInterval(coming.get(a.id));
    coming.delete(a.id);
    Object.assign(local.models.find((m) => m.id === a.id)!, { state: "missing", tasks: [] });
    tellLocal();
  },
  local_forget: (a) => {
    local.models.forEach((x) => (x.tasks = x.tasks.filter((t) => t !== a.task)));
    tellLocal();
  },
  local_delete: (a) => {
    Object.assign(local.models.find((m) => m.id === a.id)!, { state: "missing", done: 0, secs: null });
    tellLocal();
  },
  list_models: (a) => MODELS[a.provider === "chatgpt" ? "chatgpt" : a.kind].map(([id, name, price]) => ({ id, name, price })),
  test_provider: async () => {
    await wait(600);
    if (scene === "trouble") throw "OpenRouter didn’t accept the key.";
    return 3;
  },
  input_devices: () => [{ id: "MacBook Microphone", label: "MacBook Microphone" }, { id: "USB Audio", label: "USB Audio" }],
  system_status: () => system,
  // In the app the user allows it in the system's settings.
  request_permission: (a) => void window.setTimeout(() => (a.kind === "system_audio" ? (hears = "granted") : Object.assign(system.environment, a.kind === "accessibility" ? { accessibility: true } : { microphone: "granted" })), 700),
  history_list: () => history,
  history_delete: (a) => {
    took = history.find((h) => h.id === a.id) ?? null;
    history = history.filter((h) => h.id !== a.id);
  },
  history_sound: (a) => hum(history.find((h) => h.id === a.id)?.audio_secs ?? 3),
  was_misheard: (a) => String(a.was)[0].toLowerCase() === String(a.now)[0].toLowerCase(),
  app_about: (a) => (a.ids as string[]).map((id) => APPS[id] ?? { id, name: id, icon: null, kind: "other" }),
  history_restore: () => void (history = [...history, ...(took ? [took] : [])].sort((a, b) => b.ts - a.ts)),
  history_again: async (a) => {
    await wait(1500);
    const h = history.find((x) => x.id === a.id)!;
    h.versions ??= [{ provider: h.stt_provider ?? "", model: h.stt_model, text: h.text, transcript: h.transcript }];
    const text = OTHERWISE.reduce((t, [is, to]) => t.replace(is, to), h.versions[0].text);
    h.versions.push({ ...a.model, text, transcript: h.transcript });
    return Object.assign(h, { stt_model: a.model.model, stt_provider: a.model.provider, text });
  },
  history_version: (a) => {
    const h = history.find((x) => x.id === a.id)!;
    const v = h.versions![a.index];
    return Object.assign(h, { stt_model: v.model, stt_provider: v.provider, text: v.text });
  },
  history_clear: (a) => void (history = a.ids ? history.filter((h) => !a.ids.includes(h.id)) : []),
  stats: () => (history.length ? { words: 12_480, audio_secs: 5_000, dictations: 486, commands: 74, latency_ms_total: 486 * 700, first_use: NOW - 90 * 24 * HOUR } : { words: 0, audio_secs: 0, dictations: 0, commands: 0, latency_ms_total: 0, first_use: 0 }),
  last_status: () =>
    latest ??
    (scene === "trouble"
      ? { phase: "error", mode: "dictate", message: "OpenRouter didn’t answer in time.", preview: null, session: 1, selection_chars: null, step: null, retryable: true, detail: null, about: "", act: null, hint: null, words: [] }
      : null) as Status | null,
  mic_test: (a) => {
    window.clearInterval(test);
    if (a.start) test = window.setInterval(() => emit("od://mic-level", Math.random() * 0.08 * (Math.sin(real() / 300) + 1)), 60);
  },
  update_now: () => newer,
  update_look: async () => {
    tellUpdate({ step: "looking", trouble: null });
    await wait(1400);
    tellUpdate(scene === "trouble" ? { step: "current", trouble: "GitHub can’t be reached." } : { step: "current", checked: Date.now() });
  },
  update_go: async () => {
    if (newer.step !== "ready") {
      for (let i = 0; i <= 50; i++) {
        tellUpdate({ step: "fetching", asked: true, share: i / 50 });
        await wait(50);
      }
      tellUpdate({ step: "ready" });
    }
    tellUpdate({ step: "installing" });
    await wait(2500);
    tellUpdate({ step: "current", asked: false, version: null, notes: null, news: true, since: "0.6.0", checked: Date.now() });
  },
  update_seen: () => tellUpdate({ news: false }),
  confirm: (a) => ask(a.title, a.text, a.yes),
  copy_text: (a) => void navigator.clipboard?.writeText(a.text).catch(() => {}),
  pick_folder: () => "/Users/tom/Documents/Meetings",

  chatgpt_status: () => chatgpt,
  chatgpt_sign_in: async (a) => {
    chatgpt = { ...chatgpt, signing_in: true };
    emit("od://chatgpt", chatgpt);
    await wait(1500);
    const other = chatgpt.others.find((o) => o.id === a.account);
    if (other) chatgpt = { ...chatgpt, email: other.email, others: [{ id: "oaiapp_2", email: chatgpt.email ?? "" }] };
    chatgpt = { ...chatgpt, signing_in: false, access: "ready", welcomed: scene !== "welcome", known: true };
    emit("od://chatgpt", chatgpt);
    return chatgpt;
  },
  chatgpt_welcomed: () => {
    chatgpt = { ...chatgpt, welcomed: true };
    emit("od://chatgpt", chatgpt);
  },
  chatgpt_sign_out: () => {
    chatgpt = { ...chatgpt, access: "signed_out" };
    emit("od://chatgpt", chatgpt);
    return true;
  },

  meetings_list: () => all.map(listed),
  meetings_search: (a) => {
    const words = String(a.query).toLowerCase().split(/\s+/).filter(Boolean);
    return all.flatMap((m) => {
      const line = m.lines.findIndex((l) => words.every((w) => l.text.toLowerCase().includes(w)));
      const passage = line >= 0 ? m.lines[line].text : [m.title, m.summary?.overview ?? ""].find((t) => words.every((w) => t.toLowerCase().includes(w)));
      const who = line >= 0 ? (m.speakers.find((s) => s.id === m.lines[line].speaker)?.label ?? null) : null;
      return passage ? [{ id: m.id, passage, line: line >= 0 ? line : null, who }] : [];
    });
  },
  meeting_names: () => ["Arjun", "Ines", "Kate", "Lena", "Mr Hanson", "Nora", "Priya"],
  meeting_templates: () => [...templates, ...settings.meetings.templates],
  meeting_now: () => now,
  meeting_start: () => begin(),
  meeting_tell_apart: (a) => {
    const m = find(a.id);
    m.company = true;
    if (now?.id === m.id) now.company = true;
    else m.summary = null;
    changed(a.id);
    if (now?.id !== m.id) summarize(m);
  },
  meeting_listen_again: (a) => summarize(Object.assign(find(a.id), { summary: null })),
  meeting_stop: finish,
  meeting_pause: (a) => void (now && (now.paused = a.paused)),
  meeting_mute: (a) => void (now && (now.muted = a.muted)),
  meeting_discard: () => {
    if (!now) return;
    window.clearInterval(clockwork);
    all.splice(all.findIndex((m) => m.id === now!.id), 1);
    now = null;
    emit("od://recording", null);
    changed("");
  },
  meeting_get: (a) => structuredClone(find(a.id)),
  meeting_delete: (a) => {
    const m = find(a.id);
    all.splice(all.indexOf(m), 1);
    gone.unshift({ m, days: 30 });
    changed(a.id);
  },
  meetings_deleted: () => gone.map(({ m, days }) => ({ brief: listed(m), days })),
  meeting_restore: (a) => {
    const i = gone.findIndex((g) => g.m.id === a.id);
    if (i < 0) return;
    all.push(gone.splice(i, 1)[0].m);
    all.sort((x, y) => y.started - x.started);
    changed(a.id);
  },
  meeting_forget: (a) => void gone.splice(a.id ? gone.findIndex((g) => g.m.id === a.id) : 0, a.id ? 1 : gone.length),
  meeting_line: (a) => ((find(a.id).lines[a.line].text = a.text), changed(a.id)),
  meeting_translate: async (a) => {
    await wait(700);
    return TONGUES[a.language] ?? [];
  },
  meetings_choose: () => ["podcast-012.mp3", "lecture maps.m4a", "landlord.mp4"],
  meetings_take: (a) => takeIn(a.paths),
  meeting_kinds: () => ["m4a", "mp3", "flac", "wav"],
  show_file: () => {},
  meetings_save_as: async (a) => {
    await wait(500);
    return ["/Users/tom/Documents/Meeting.pdf", a.ids.length];
  },
  meeting_rename: (a) => (Object.assign(find(a.id), { title: a.title, titled: true }), changed(a.id)),
  meeting_notes: (a) => void (find(a.id).notes = a.notes),
  meeting_action: (a) => ((find(a.id).summary!.actions[a.index].done = a.done), changed(a.id)),
  meeting_record: (a) => (Object.assign(find(a.id), { summary: a.summary, edited: true }), changed(a.id)),
  meeting_name_speaker: (a) => {
    const m = find(a.id);
    const [was, same] = [m.speakers.find((s) => s.id === a.speaker)!, m.speakers.find((s) => s.known && s.label === a.name)];
    if (same) {
      m.lines.forEach((l) => l.speaker === a.speaker && (l.speaker = same.id));
      m.speakers = m.speakers.filter((s) => s !== was);
    } else {
      if (m.summary) m.summary = JSON.parse(JSON.stringify(m.summary).replaceAll(was.label, a.name));
      Object.assign(was, { label: a.name, known: true });
    }
    changed(a.id);
  },
  meeting_me: (a) => (find(a.id).speakers.forEach((s) => (s.me = s.id === a.speaker)), changed(a.id)),
  meeting_reassign: (a) => {
    const m = find(a.id);
    const to = a.speaker ?? Math.max(...m.speakers.map((s) => s.id)) + 1;
    if (a.speaker === null) m.speakers.push({ id: to, label: `Speaker ${to}`, known: false, me: false, secs: 1 });
    m.lines.slice(a.from, a.to).forEach((l) => (l.speaker = to));
    changed(a.id);
  },
  meeting_places: (a) => places(find(a.id), a.word),
  meeting_replace: (a) => {
    const m = find(a.id);
    const count = places(m, a.from);
    m.lines.forEach((l) => (l.text = l.text.replace(alone(a.from), a.to)));
    if (m.summary) m.summary = JSON.parse(JSON.stringify(m.summary).replace(alone(a.from), a.to));
    changed(a.id);
    return count;
  },
  meeting_summarize: (a) => summarize(Object.assign(find(a.id), { template: a.template, wishes: a.wishes })),
  meeting_retry: (a) => summarize(find(a.id)),
  meeting_ask: async (a) => {
    await wait(1400);
    const answer =
      "You promised little yourself, but you asked others for four things:\n\n- Priya writes to the two accounts [10, 11] and sends Lena the offer tomorrow [38].\n- Kate drafts the announcement by the end of January [26, 27].\n- Nora buys the tickets before Friday [46].\n\nYou also said that you would look at the numbers for the free plan before deciding in January [31].";
    find(a.id).asked.push({ question: a.question, answer });
    changed(a.id);
    return answer;
  },
  meetings_ask: async (a) => {
    await wait(1700);
    if (scene === "trouble") throw { text: "Your ChatGPT plan has reached its limit until 17:40.", fix: "usage" };
    if (/decid|decision|price|cost/i.test(a.question))
      return {
        text: "The Pro plan goes from 12 to 15 dollars a month. [1]\n- Whoever is there already keeps the old price for a year [1]\n- It starts on 1 March [2]\n- Kate drafts the announcement by the end of January [3]",
        sources: [
          { id: "demo", line: 19, at: lines[19].start },
          { id: "demo", line: 25, at: lines[25].start },
          { id: "demo", line: 26, at: lines[26].start },
        ],
      };
    if (/promis|my|\bi\b/i.test(a.question))
      return {
        text: "You have four things to do.\n- Look at the numbers of the free plan before January [1]\n- Send Ines the format for the import [2]\n- Name a contact for Rotterdam [2]\n- Ask Nora about on-call duty [3]",
        sources: [
          { id: "demo", line: 30, at: lines[30].start },
          { id: "hanson", line: null, at: 0 },
          { id: "arjun", line: null, at: 0 },
        ],
      };
    const all = /lisbon/i.test(a.question);
    return all
      ? {
          text: "Kate and Nora go to Lisbon. [1]\nNora buys the two tickets before Friday, when the early price ends. [2]",
          sources: [
            { id: "demo", line: 44, at: lines[44].start },
            { id: "demo", line: 45, at: lines[45].start },
          ],
        }
      : {
          text: "Three things are still open. Hanson Logistics waits for two of them.\n- Send Ines the format for the import [2]\n- Name a contact for Rotterdam [2]\n- Tell Lena how it goes on, by Tuesday [3]",
          sources: [
            { id: "demo", line: 12, at: lines[12].start },
            { id: "hanson", line: null, at: 0 },
            { id: "lena", line: null, at: 0 },
          ],
        };
  },
  trigger: (a) => {
    if (a.action === "dictate" || a.action === "command") return dictate(a.action);
    if (a.action === "stop" && dictating) return dictate("dictate");
    if (a.action === "cancel") return quiet("cancelled", "Cancelled");
  },
  meeting_forget_answer: (a) => (find(a.id).asked.splice(a.index, 1), changed(a.id)),
  meeting_delete_sound: (a) => ((find(a.id).sound = false), changed(a.id)),
  meeting_sound_path: () => null,
  meeting_sound: (a) => silence(find(a.id).secs),
  meeting_hearing: () => ({ system: hears }),
  "plugin:window|is_maximized": () => false,
  at_login: () => true,
};

export function pretend() {
  mockWindows("main");
  mockIPC(
    async (command, args) => {
      const f = commands[command];
      if (!f) return console.info("not pretended:", command, args);
      return structuredClone(await f(args ?? {}));
    },
    { shouldMockEvents: true },
  );
  if (query.has("record")) window.setTimeout(() => begin(query.get("record") === "room"), 0);
}
