import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { useEffect, useRef, useState } from "react";

// ---------------------------------------------------------------------------------------------
// Types (mirror src-tauri/src/settings.rs and friends)
// ---------------------------------------------------------------------------------------------

/** Who turns speech into text, or writes texts. `local` is this computer itself. */
export type ProviderId = "local" | Account;
/** Those that need an account, a key or an address. */
export type Account = "chatgpt" | "openrouter" | "openai" | "groq" | "mistral" | "gemini" | "anthropic" | "custom";

export interface ProviderConfig {
  api_key: string;
  base_url: string;
}

export interface ModelRef {
  /** Nobody, if it is empty: the job isn't done. */
  provider: ProviderId | "";
  model: string;
}

export interface Replacement {
  from: string;
  to: string;
}

export interface QuickAction {
  id: string;
  name: string;
  prompt: string;
  icon: string;
}

export type HotkeyMode = "toggle" | "hold" | "hybrid";
export type HotkeyBackend = "auto" | "evdev" | "portal" | "native" | "disabled";
export type SelectionMethod = "copy" | "primary" | "none";
export type OutputMethod = "paste" | "type" | "clipboard";
/** They are taken out of the recording, silent for as long, stopped for as long (Linux), or left alone. */
export type Playing = "left_out" | "muted" | "paused" | "heard";
/** Whether OpenDictate can hear what the computer plays. */
export type Hearing = "granted" | "denied" | "undetermined" | "unsupported";
export type PasteShortcut = "auto" | "ctrl_v" | "ctrl_shift_v" | "shift_insert";
export type OverlayPosition = "bottom" | "top";
/** How much a model thinks before it answers. */
export type Reasoning = "off" | "low" | "medium" | "high" | "default";
export type Theme = "system" | "light" | "dark";

/** What kind of meeting it is, and what its record should look like. */
export interface Template {
  id: string;
  name: string;
  prompt: string;
}

export type Tone = "proper" | "natural" | "relaxed";
/** A name that was learned, and what it was mistaken for. */
export interface Learned {
  word: string;
  was: string;
}

export interface Settings {
  version: number;
  onboarded: boolean;
  providers: Record<Account, ProviderConfig>;
  dictation: {
    stt: ModelRef;
    language: string;
    vocabulary: string;
    polish: boolean;
    polish_model: ModelRef;
    polish_reasoning: Reasoning;
    polish_prompt: string;
    replacements: Replacement[];
    trailing_space: boolean;
    /** The words appear in the strip while somebody speaks. */
    live: boolean;
    /** They may come from a service. What is said is sent twice then. */
    live_online: boolean;
    /** How it sounds, by where it is typed: "mail", "chat", an app, or "else": everywhere that isn't among them. */
    tones: { where: string; tone: Tone }[];
    /** A name that is corrected after it was typed is remembered. */
    learns: boolean;
    learned: Learned[];
    /** Days the sound of a dictation is kept; 0 = not at all. */
    keep_sound_days: number;
  };
  command: {
    enabled: boolean;
    llm: ModelRef;
    reasoning: Reasoning;
    trigger_word: string;
    selection_method: SelectionMethod;
    prompt_selection: string;
    prompt_generate: string;
    temperature: number;
    quick_actions: QuickAction[];
  };
  hotkeys: {
    backend: HotkeyBackend;
    dictate: string;
    dictate_mode: HotkeyMode;
    command: string;
    command_mode: HotkeyMode;
    hold_threshold_ms: number;
    escape_cancels: boolean;
    /** Starts and ends the recording of a meeting; empty = no shortcut. */
    meeting: string;
  };
  meetings: {
    stt: ModelRef;
    llm: ModelRef;
    /** How much the model thinks about the summary itself. */
    reasoning: Reasoning;
    /** Empty = the same as for dictations. */
    language: string;
    /** The language of the record, by its English name; empty = the one people spoke. */
    record_language: string;
    my_name: string;
    template: string;
    templates: Template[];
    instructions: string;
    check: boolean;
    /** Days; 0 = delete the sound once it is written down, null = never. */
    keep_audio_days: number | null;
    /** End a recording after this many minutes without a word; 0 = never. */
    quiet_minutes: number;
    folder: string;
    remind: boolean;
  };
  audio: {
    input_device: string;
    sounds: boolean;
    sound_volume: number;
    max_seconds: number;
    trim_silence: boolean;
    /** What happens to music and videos while somebody dictates. */
    playing: Playing;
    /** It was said once that macOS has to allow that. */
    playing_offered: boolean;
  };
  output: {
    method: OutputMethod;
    paste_shortcut: PasteShortcut;
    restore_clipboard: boolean;
  };
  general: {
    show_overlay: boolean;
    overlay_position: OverlayPosition;
    /** The tray icon (macOS: the menu bar icon). */
    show_tray_icon: boolean;
    history_enabled: boolean;
    history_limit: number;
    start_hidden: boolean;
    theme: Theme;
    check_updates: boolean;
  };
}

export interface ProviderInfo {
  id: ProviderId;
  name: string;
  base_url: string;
  stt: "open_router_json" | "multipart" | "local" | "none";
  llm: boolean;
  key_url: string;
  key_hint: string;
  needs_key: boolean;
}

export interface ModelInfo {
  id: string;
  name: string;
  price: string | null;
}

export type Mode = "dictate" | "command" | "pending" | "action";
export type Phase = "idle" | "recording" | "processing" | "done" | "error" | "cancelled" | "notice";

export interface Status {
  phase: Phase;
  mode: Mode;
  message: string | null;
  preview: string | null;
  session: number;
  selection_chars: number | null;
  step: "transcribing" | "thinking" | "polishing" | "inserting" | null;
  retryable: boolean;
  /** The second line of a notice. */
  detail: string | null;
  about: "" | "recording" | "error" | "done";
  /** What a click does (only on macOS, where the strip can be clicked). */
  act: "record_call" | "retry" | "cancel" | "hear_playing" | { show: string } | { unlearn: string } | null;
  /** How to end the recording, for whoever has not done it often. */
  hint: string | null;
  /** What was said, word by word, and what is typed for it. Empty, if that can't be shown. */
  words: { said: string; typed: string; tight: boolean }[];
  /** What was understood so far, while somebody still speaks. The last of them can still change. */
  live?: string[];
}

export interface HistoryEntry {
  /** It can still be listened to, and written once more. */
  sound?: boolean;
  /** Whose model wrote it down. */
  stt_provider?: string;
  /** What others made of the same words. The first is what was typed. */
  versions?: { provider: string; model: string; text: string; transcript: string }[];
  id: number;
  ts: number;
  kind: "dictation" | "command" | "action";
  text: string;
  transcript: string;
  selection: string | null;
  audio_secs: number;
  latency_ms: number;
  stt_model: string;
  llm_model: string | null;
  words: number;
  inserted: boolean;
  /** Its identifier. What it is called and looks like is asked for (src/components/AppIcon.tsx). */
  app: string | null;
}

/** An app of this computer. */
export interface AppAbout {
  id: string;
  name: string;
  /** A picture, as an address. */
  icon: string | null;
  /** What is written in it. */
  kind: "mail" | "chat" | "other";
}

export interface Stats {
  words: number;
  audio_secs: number;
  dictations: number;
  commands: number;
  latency_ms_total: number;
  first_use: number;
}

/** What there is to know about newer versions. */
export interface Update {
  step: "current" | "looking" | "found" | "fetching" | "ready" | "installing";
  /** What brings one: OpenDictate, whatever brought this copy, or OpenDictate once it was moved. */
  way: "itself" | "package" | "moved";
  /** It can be put in place without anybody having to do something for it. */
  quiet: boolean;
  version: string | null;
  notes: string | null;
  /** How much of it is here, 0 to 1. */
  share: number;
  /** Somebody wants it now, and doesn't just let it come. */
  asked: boolean;
  checked: number | null;
  /** Why nothing came of it the last time. */
  trouble: string | null;
  /** This version is new here, and nobody has looked at what is new in it. */
  news: boolean;
  /** The version that was here before the news, for as long as this one runs. */
  since: string | null;
}

// Meetings (src-tauri/src/meetings) ----------------------------------------------------------

/** A call, people around one microphone, or a recording made with something else. */
export type MeetingKind = "computer" | "room" | "file";
export type MeetingState = "recording" | "transcribing" | "summarizing" | "ready" | "failed";

/** What went wrong, and where it can be put right. */
export interface Trouble {
  text: string;
  fix: "models" | "chatgpt" | "usage" | "microphone" | "system_audio" | "folder" | null;
}

export interface Brief {
  /** How far it is written down, 0 to 1. Nothing while it waits for others. */
  part?: number | null;
  id: string;
  started: number;
  secs: number;
  kind: MeetingKind;
  state: MeetingState;
  title: string;
  people: string[];
  overview: string;
  open: number;
  trouble: boolean;
  /** The small print: who speaks, one sign for each bar. A digit is the number of a colour, `?`
   *  somebody nobody can tell, `.` nobody. */
  voices: string;
  /** How loud it is there, `a` to `z`. Empty when that isn't known. */
  levels: string;
}

/** A meeting that was deleted, and how many days are left to get it back. */
export interface Gone {
  brief: Brief;
  days: number;
}

/** A statement, and the lines of the transcript that show it. */
export interface Point {
  text: string;
  refs: number[];
  /** Where it comes from when the model named no line. */
  origin?: "notes" | "unknown";
}

export interface Action {
  task: string;
  owner: string | null;
  due: string | null;
  due_date: string | null;
  refs: number[];
  origin?: Point["origin"];
  done: boolean;
}

export interface Summary {
  overview: string;
  topics: { title: string; points: Point[] }[];
  decisions: Point[];
  actions: Action[];
  questions: Point[];
  language: string;
  template: string;
  model: string;
  written: number;
}

export interface Line {
  start: number;
  end: number;
  speaker: number | null;
  text: string;
}

export interface Person {
  id: number;
  label: string;
  /** The label is a name, not a number. */
  known: boolean;
  me: boolean;
  secs: number;
}

export interface Progress {
  doing: "transcribing" | "reading" | "writing" | "checking";
  done: number | null;
  hitch: Trouble | null;
}

export interface Meeting {
  id: string;
  started: number;
  secs: number;
  kind: MeetingKind;
  /** Others took part through the computer. Then whoever was at the microphone is the user. */
  call: boolean;
  /** Unless others sat there, too. */
  company: boolean;
  state: MeetingState;
  trouble: Trouble | null;
  title: string;
  titled: boolean;
  notes: string;
  template: string;
  wishes: string;
  summary: Summary | null;
  edited: boolean;
  asked: { question: string; answer: string }[];
  people: string[];
  file: string | null;
  lines: Line[];
  speakers: Person[];
  /** What the user is called in it, also when they only listened. */
  me: string | null;
  /** Seconds that are written down. */
  written: number;
  /** How loud it was, from the beginning to the end, `a` to `z`. Empty when that isn't known. */
  levels: string;
  sound: boolean;
  work: Progress | null;
  /** The section titles in the language of the record. */
  headings: { decisions: string; actions: string; questions: string; notes: string; transcript: string };
}

/** The recording that is running. */
export interface Now {
  id: string;
  call: boolean;
  company: boolean;
  secs: number;
  paused: boolean;
  muted: boolean;
  mic: number;
  system: number;
  problem: Trouble | null;
}

export interface Hit {
  id: string;
  passage: string;
  line: number | null;
  /** Who said it, where it is a line of the transcript. */
  who?: string | null;
}

/** What goes into a file. */
export interface How {
  end: string;
  parts: { summary: boolean; transcript: boolean; notes: boolean; names: boolean; times: boolean };
  /** The transcript in this language, if it was translated. */
  language: string | null;
}

/** An answer about all meetings. `[1]` in it stands for the first of the sources. */
export interface Answered {
  text: string;
  /** Without a line, the meeting as a whole is meant. */
  sources: { id: string; line: number | null; at: number }[];
}

/** What a model on this computer is for. */
export type LocalTask = "dictation" | "meetings";

/** A speech model that runs on this computer (src-tauri/src/local). */
export interface LocalModel {
  id: string;
  /** Turns speech into text, or tells voices apart. */
  kind: "speech" | "voices";
  name: string;
  by: string;
  licence: string;
  languages: string[];
  /** Bytes. */
  size: number;
  state: "missing" | "coming" | "trying" | "here";
  /** How much of it has been downloaded, in bytes. */
  done: number;
  /** What it will be used for as soon as it is here. */
  tasks: LocalTask[];
  /** How long it takes for a few seconds of speech. */
  secs: number | null;
  problem: string | null;
}

export interface Local {
  models: LocalModel[];
  /** What does the work. `strong`: large models are quick on it. */
  chip: { name: string; strong: boolean } | null;
}

export interface ChatGpt {
  access: "signed_out" | "ready" | "plan_off";
  email: string | null;
  known: boolean;
  /** Accounts used before this one. */
  others: { id: string; email: string }[];
  signing_in: boolean;
  welcomed: boolean;
  /** The last change is not on the disk yet. */
  unsaved: boolean;
}

export interface SystemStatus {
  version: string;
  environment: {
    os: "linux" | "macos" | "windows";
    session_type: string;
    desktop: string;
    input_access: boolean;
    uinput_access: boolean;
    relogin_required: boolean;
    layer_shell: boolean;
    overlay_available: boolean;
    /** macOS: may paste into other apps, read the selection and watch single-key shortcuts. */
    accessibility: boolean;
    microphone: "granted" | "denied" | "restricted" | "undetermined";
  };
  hotkeys: {
    backend: string;
    ok: boolean;
    message: string;
    portal_triggers: [string, string][];
  };
  injection_ok: boolean;
  injection_error: string | null;
}

// ---------------------------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------------------------

export const api = {
  getSettings: () => invoke<Settings>("get_settings"),
  saveSettings: (settings: Settings) => invoke<void>("save_settings", { settings }),
  resetSettings: () => invoke<Settings>("reset_settings"),
  defaultSettings: () => invoke<Settings>("default_settings"),
  defaultPrompts: () => invoke<{ polish: string; selection: string; generate: string }>("default_prompts"),
  providers: () => invoke<ProviderInfo[]>("providers_info"),
  /** `own`: a key, or a server, that isn't saved yet. */
  listModels: (provider: ProviderId, kind: "stt" | "llm", own?: ProviderConfig) => invoke<ModelInfo[]>("list_models", { provider, kind, own }),
  testProvider: (provider: ProviderId, own: ProviderConfig) => invoke<number>("test_provider", { provider, own }),
  inputDevices: () => invoke<{ id: string; label: string }[]>("input_devices"),
  systemStatus: () => invoke<SystemStatus>("system_status"),
  reapplyHotkeys: () => invoke<SystemStatus["hotkeys"]>("reapply_hotkeys"),
  history: () => invoke<HistoryEntry[]>("history_list"),
  deleteHistory: (id: number) => invoke<void>("history_delete", { id }),
  restoreHistory: (id: number) => invoke<void>("history_restore", { id }),
  /** The same sound, written down by another model. */
  writeAgain: (id: number, model: ModelRef) => invoke<HistoryEntry>("history_again", { id, model }),
  /** Which of its versions counts. */
  chooseVersion: (id: number, index: number) => invoke<HistoryEntry>("history_version", { id, index }),
  /** Several at once, for good, or all of them. */
  clearHistory: (ids?: number[]) => invoke<void>("history_clear", { ids }),
  /** What was said, as a WAV file. */
  historySound: (id: number) => invoke<ArrayBuffer>("history_sound", { id }),
  wasMisheard: (was: string, now: string) => invoke<boolean>("was_misheard", { was, now }),
  appAbout: (ids: string[]) => invoke<AppAbout[]>("app_about", { ids }),
  /** Shows a file in its folder. */
  showFile: (path: string) => invoke<void>("show_file", { path }),
  stats: () => invoke<Stats>("stats"),
  lastStatus: () => invoke<Status | null>("last_status"),
  /** The strip tells where it is, or only asks: does its window have to be cut out around it? */
  cutStrip: (at: number[] | null) => invoke<boolean>("cut_strip", { at }),
  trigger: (action: "dictate" | "command" | "stop" | "cancel" | "retry" | "action", arg?: string) =>
    invoke<void>("trigger", { action, arg }),
  copy: (text: string) => invoke<void>("copy_text", { text }),
  playSound: (name: string) => invoke<void>("play_sound", { name }),
  micTest: (start: boolean, device?: string) => invoke<void>("mic_test", { start, device }),
  fixPermissions: (inputGroup: boolean) => invoke<string>("fix_permissions", { inputGroup }),
  pauseHotkeys: (paused: boolean) => invoke<void>("pause_hotkeys", { paused }),
  /** Quits OpenDictate (closing its window only hides it). */
  quit: () => invoke<void>("quit"),
  openShortcutSettings: () => invoke<void>("open_shortcut_settings"),
  /** Opens a page in the browser. */
  openUrl: (url: string) => invoke<void>("open_url", { url }),
  updateNow: () => invoke<Update>("update_now"),
  /** What comes of it is told with `od://update`. */
  updateLook: () => invoke<void>("update_look"),
  /** Starts again as the newest version. `page`: where the window goes on then. */
  updateGo: (page: string | null) => invoke<void>("update_go", { page }),
  updateSeen: () => invoke<void>("update_seen"),
  /** macOS: shows the system prompt for a privacy permission. */
  requestPermission: (kind: "accessibility" | "microphone" | "system_audio") => invoke<void>("request_permission", { kind }),
  /** macOS: opens System Settings → Privacy & Security at the given pane. */
  openPrivacySettings: (pane: "accessibility" | "microphone" | "input_monitoring" | "system_audio") =>
    invoke<void>("open_privacy_settings", { pane }),
  /** Whether OpenDictate opens when somebody logs in. The system knows that, not the settings. */
  atLogin: () => invoke<boolean>("at_login"),
  setAtLogin: (on: boolean) => invoke<void>("set_at_login", { on }),
  /** A question of the system's own kind. */
  confirm: (title: string, text: string, yes: string) => invoke<boolean>("confirm", { title, text, yes }),
  pickFolder: (start: string) => invoke<string | null>("pick_folder", { start }),

  local: () => invoke<Local>("local_models"),
  /** Downloads a model, unless it is here, and uses it for these tasks from then on. */
  localFetch: (id: string, tasks: LocalTask[]) => invoke<void>("local_fetch", { id, tasks }),
  localStop: (id: string) => invoke<void>("local_stop", { id }),
  /** What does this now is what the user wants: a model on its way here isn't to take over. */
  localForget: (task: LocalTask) => invoke<void>("local_forget", { task }),
  localDelete: (id: string) => invoke<void>("local_delete", { id }),

  chatgpt: () => invoke<ChatGpt>("chatgpt_status"),
  /** Opens the browser and waits until the user has signed in there. With the account used last, with one of the others, or with a "new" one. */
  chatgptSignIn: (account?: string) => invoke<ChatGpt>("chatgpt_sign_in", { account }),
  chatgptCancel: () => invoke<void>("chatgpt_cancel"),
  /** Returns whether OpenAI confirmed it. */
  chatgptSignOut: () => invoke<boolean>("chatgpt_sign_out"),
  chatgptWelcomed: () => invoke<void>("chatgpt_welcomed"),
};

/** What can be done with meetings. Errors are `Trouble`s. */
export const meetings = {
  list: () => invoke<Brief[]>("meetings_list"),
  search: (query: string) => invoke<Hit[]>("meetings_search", { query }),
  names: () => invoke<string[]>("meeting_names"),
  templates: () => invoke<Template[]>("meeting_templates"),
  now: () => invoke<Now | null>("meeting_now"),
  start: () => invoke<string>("meeting_start"),
  /** Not only the user is at the microphone. */
  tellApart: (id: string) => invoke<void>("meeting_tell_apart", { id }),
  listenAgain: (id: string) => invoke<void>("meeting_listen_again", { id }),
  stop: () => invoke<string | null>("meeting_stop"),
  pause: (paused: boolean) => invoke<void>("meeting_pause", { paused }),
  mute: (muted: boolean) => invoke<void>("meeting_mute", { muted }),
  discard: () => invoke<void>("meeting_discard"),
  get: (id: string) => invoke<Meeting>("meeting_get", { id }),
  /** It goes to those that were deleted, and stays there for 30 days. */
  delete: (id: string) => invoke<void>("meeting_delete", { id }),
  deleted: () => invoke<Gone[]>("meetings_deleted"),
  restore: (id: string) => invoke<void>("meeting_restore", { id }),
  /** For good. Without an id: all of them. */
  forget: (id: string | null) => invoke<void>("meeting_forget", { id }),
  /** What a line of the transcript says. */
  line: (id: string, line: number, text: string) => invoke<void>("meeting_line", { id, line, text }),
  /** Every line in another language. */
  translate: (id: string, language: string) => invoke<string[]>("meeting_translate", { id, language }),
  /** Asks for recordings on this computer. */
  choose: () => invoke<string[]>("meetings_choose"),
  /** Several files, one after the other. */
  take: (paths: string[]) => invoke<string[]>("meetings_take", { paths }),
  /** The kinds of sound files that can be written here. */
  kinds: () => invoke<string[]>("meeting_kinds"),
  /** Returns the first file and how many there are, or null if the user thought better of it. */
  saveAs: (ids: string[], how: How) => invoke<[path: string, files: number] | null>("meetings_save_as", { ids, how }),
  rename: (id: string, title: string) => invoke<void>("meeting_rename", { id, title }),
  notes: (id: string, notes: string) => invoke<void>("meeting_notes", { id, notes }),
  action: (id: string, index: number, done: boolean) => invoke<void>("meeting_action", { id, index, done }),
  record: (id: string, summary: Summary) => invoke<void>("meeting_record", { id, summary }),
  /** A name somebody else in the meeting has already makes the two one person. */
  nameSpeaker: (id: string, speaker: number, name: string) => invoke<void>("meeting_name_speaker", { id, speaker, name }),
  me: (id: string, speaker: number) => invoke<void>("meeting_me", { id, speaker }),
  /** Lines `from..to` were said by `speaker`, or (null) by someone new. */
  reassign: (id: string, from: number, to: number, speaker: number | null) => invoke<void>("meeting_reassign", { id, from, to, speaker }),
  /** In how many places of the transcript and the summary a word stands. */
  places: (id: string, word: string) => invoke<number>("meeting_places", { id, word }),
  replace: (id: string, from: string, to: string) => invoke<number>("meeting_replace", { id, from, to }),
  summarize: (id: string, template: string | null, wishes: string | null) => invoke<void>("meeting_summarize", { id, template, wishes }),
  retry: (id: string) => invoke<void>("meeting_retry", { id }),
  ask: (id: string, question: string) => invoke<string>("meeting_ask", { id, question }),
  /** A question about all of them. `before`: earlier questions and answers. Nothing of it is kept. */
  askAll: (question: string, before: [string, string][]) => invoke<Answered>("meetings_ask", { question, before }),
  forgetAnswer: (id: string, index: number) => invoke<void>("meeting_forget_answer", { id, index }),
  copy: (id: string, what: "record" | "transcript" | "everything") => invoke<void>("meeting_copy", { id, what }),
  deleteSound: (id: string) => invoke<void>("meeting_delete_sound", { id }),
  soundPath: (id: string) => invoke<string | null>("meeting_sound_path", { id }),
  sound: (id: string) => invoke<ArrayBuffer>("meeting_sound", { id }),
  hearing: () => invoke<{ system: Hearing }>("meeting_hearing"),
};

/** Subscribes to a backend event for the lifetime of the component. */
export function useEvent<T>(name: string, handler: (payload: T) => void) {
  const ref = useRef(handler);
  ref.current = handler;
  useEffect(() => {
    let un: UnlistenFn | undefined;
    let cancelled = false;
    listen<T>(name, (e) => ref.current(e.payload)).then((u) => {
      if (cancelled) u();
      else un = u;
    });
    return () => {
      cancelled = true;
      un?.();
    };
  }, [name]);
}

export function errorText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e && typeof e === "object") {
    if ("text" in e) return String((e as Trouble).text);
    if ("message" in e) return String((e as { message: unknown }).message);
  }
  return String(e);
}

/** An error with the way to put it right, when it came with one. */
export function asTrouble(e: unknown): Trouble {
  if (e && typeof e === "object" && "text" in e) return e as Trouble;
  return { text: errorText(e), fix: null };
}

/** Built-in prompts, loaded once (custom prompts are stored only when edited). */
let promptCache: Promise<{ polish: string; selection: string; generate: string }> | null = null;
export function useDefaultPrompts() {
  const [p, setP] = useState<{ polish: string; selection: string; generate: string } | null>(null);
  useEffect(() => {
    promptCache ??= api.defaultPrompts();
    promptCache.then(setP);
  }, []);
  return p;
}
