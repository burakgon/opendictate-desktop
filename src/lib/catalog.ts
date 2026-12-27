import type { Local, LocalModel, ModelRef, ProviderId, Reasoning, Settings } from "./api";
import { computer } from "./platform";

export interface Suggestion {
  id: string;
  name: string;
  /** What it is good for, in a few words. */
  note?: string;
}

type Catalog = Partial<Record<ProviderId, Suggestion[]>>;

/** Shown above the full list of a provider. The first one is what a new user gets. */
const DICTATION: Catalog = {
  openrouter: [
    { id: "openai/gpt-transcribe", name: "GPT Transcribe", note: "Accurate and quick" },
    { id: "microsoft/mai-transcribe-2.5", name: "MAI-Transcribe 2.5", note: "Just as good, a third of the price" },
    { id: "mistralai/voxtral-mini-transcribe-3-1", name: "Voxtral Mini Transcribe 3.1", note: "The quickest" },
    { id: "elevenlabs/scribe-v3", name: "ElevenLabs Scribe v3", note: "Accurate" },
    { id: "openai/whisper-large-v3-turbo", name: "Whisper Large v3 Turbo", note: "The least expensive" },
  ],
  openai: [
    { id: "gpt-transcribe", name: "GPT Transcribe", note: "Accurate and quick" },
  ],
  groq: [
    { id: "whisper-large-v3-turbo", name: "Whisper Large v3 Turbo", note: "The quickest" },
    { id: "whisper-large-v3", name: "Whisper Large v3", note: "More accurate" },
  ],
  mistral: [
    { id: "voxtral-mini-transcribe-3", name: "Voxtral Mini Transcribe 3", note: "Quick" },
    { id: "voxtral-small-transcribe-3", name: "Voxtral Small Transcribe 3", note: "The larger one" },
  ],
  custom: [
    { id: "whisper-1", name: "whisper-1" },
    { id: "Systran/faster-whisper-large-v3", name: "faster-whisper large-v3", note: "For speaches" },
  ],
};

/** For meetings it matters that voices are told apart. */
const MEETINGS: Catalog = {
  openrouter: [
    { id: "microsoft/mai-transcribe-2.5", name: "MAI-Transcribe 2.5", note: "Tells voices apart, many languages" },
    { id: "elevenlabs/scribe-v3", name: "ElevenLabs Scribe v3", note: "Tells voices apart" },
    { id: "deepgram/nova-3", name: "Deepgram Nova-3", note: "Tells voices apart" },
    { id: "openai/whisper-large-v3-turbo", name: "Whisper Large v3 Turbo", note: "Inexpensive, doesn’t tell voices apart" },
  ],
  openai: [
    // OpenAI shuts it down on 26 February 2027 and has nothing else that tells voices apart.
    { id: "gpt-4o-transcribe-diarize", name: "GPT-4o Transcribe Diarize", note: "Tells voices apart, until February 2027" },
    { id: "gpt-transcribe", name: "GPT Transcribe", note: "Doesn’t tell voices apart" },
  ],
  mistral: [
    { id: "voxtral-mini-transcribe-3", name: "Voxtral Mini Transcribe 3", note: "Tells voices apart" },
    { id: "voxtral-small-transcribe-3", name: "Voxtral Small Transcribe 3", note: "Tells voices apart" },
  ],
  groq: [{ id: "whisper-large-v3-turbo", name: "Whisper Large v3 Turbo", note: "Quick, doesn’t tell voices apart" }],
  custom: DICTATION.custom,
};

const TEXTS: Catalog = {
  chatgpt: [
    { id: "gpt-6-luna", name: "GPT-6 Luna", note: "Quick" },
    { id: "gpt-6.2-sol", name: "GPT-6.2 Sol", note: "The best choice for summaries" },
    { id: "gpt-6.3-astra", name: "GPT-6.3 Astra", note: "The strongest, uses more of your plan" },
  ],
  openrouter: [
    { id: "anthropic/claude-haiku-5.5", name: "Claude Haiku 5.5", note: "Quick" },
    { id: "openai/gpt-6-luna", name: "GPT-6 Luna", note: "Quick" },
    { id: "anthropic/claude-sonnet-5.6", name: "Claude Sonnet 5.6", note: "Writes the best summaries" },
    { id: "openai/gpt-6.2-sol", name: "GPT-6.2 Sol", note: "Good summaries" },
    { id: "google/gemini-4-hydrogen", name: "Gemini 4 Hydrogen", note: "Good summaries" },
    { id: "mistralai/mistral-5-flash", name: "Mistral 5 Flash", note: "The least expensive" },
  ],
  openai: [
    { id: "gpt-6-luna", name: "GPT-6 Luna", note: "Quick" },
    { id: "gpt-6.2-sol", name: "GPT-6.2 Sol", note: "Good summaries" },
    { id: "gpt-6.1-terra", name: "GPT-6.1 Terra", note: "In between" },
  ],
  anthropic: [
    { id: "claude-haiku-5-5", name: "Claude Haiku 5.5", note: "Quick" },
    { id: "claude-sonnet-5-6", name: "Claude Sonnet 5.6", note: "Writes the best summaries" },
    { id: "claude-opus-5-6", name: "Claude Opus 5.6", note: "The strongest" },
  ],
  gemini: [
    { id: "gemini-3.5-flash-lite", name: "Gemini 3.5 Flash Lite", note: "Quick" },
    { id: "gemini-3.8-flash", name: "Gemini 3.8 Flash", note: "Good summaries" },
  ],
  mistral: [
    { id: "mistral-small-latest", name: "Mistral Small", note: "Quick" },
    { id: "mistral-large-latest", name: "Mistral Large", note: "Good summaries" },
  ],
};

/** What a model is needed for. */
export type Job = "dictation" | "polish" | "command" | "meeting_speech" | "meeting_text";
/** Those that turn speech into text, and those that write. */
export const SPEECH: Job[] = ["dictation", "meeting_speech"];
export const TEXT: Job[] = ["polish", "command", "meeting_text"];
/** Who does a job. */
export const doing = (s: Settings, job: Job): ModelRef => ({ dictation: s.dictation.stt, meeting_speech: s.meetings.stt, polish: s.dictation.polish_model, command: s.command.llm, meeting_text: s.meetings.llm })[job];
export function assign(s: Settings, job: Job, model: ModelRef) {
  if (job === "dictation") s.dictation.stt = model;
  else if (job === "meeting_speech") s.meetings.stt = model;
  else if (job === "polish") s.dictation.polish_model = model;
  else if (job === "command") s.command.llm = model;
  else s.meetings.llm = model;
}

/** How much it thinks before it answers. Only those that write do. */
export const levelOf = (s: Settings, job: Job): Reasoning | null => (job === "polish" ? s.dictation.polish_reasoning : job === "command" ? s.command.reasoning : job === "meeting_text" ? s.meetings.reasoning : null);
export function setLevel(s: Settings, job: Job, level: Reasoning) {
  if (job === "polish") s.dictation.polish_reasoning = level;
  else if (job === "command") s.command.reasoning = level;
  else if (job === "meeting_text") s.meetings.reasoning = level;
}

export function suggestions(job: Job, provider: ProviderId | ""): Suggestion[] {
  if (!provider) return [];
  return (job === "dictation" ? DICTATION : job === "meeting_speech" ? MEETINGS : TEXTS)[provider] ?? [];
}

export function modelName(job: Job, provider: ProviderId | "", id: string): string {
  return suggestions(job, provider).find((s) => s.id === id)?.name ?? id;
}

/** The model to begin with when a provider is chosen for a job. */
export function firstModel(job: Job, provider: ProviderId): string {
  const all = suggestions(job, provider);
  const good = job === "meeting_text" ? all.find((s) => /summaries/.test(s.note ?? "")) : undefined;
  return (good ?? all[0])?.id ?? "";
}

/** Gives every job whose model can't be used to one that can. What nobody is to do stays that
 *  way, and what was meant to stay on this computer never leaves it by itself. */
export function fitModels(s: Settings, usable: (model: Partial<ModelRef>) => boolean, local: Local) {
  const first = (job: Job, p: ProviderId) => (p === "local" ? (local.models.find((m) => m.kind === "speech" && m.state === "here")?.id ?? "") : firstModel(job, p));
  const choose = (job: Job, now: ModelRef, order: ProviderId[]): ModelRef => {
    if (!now.provider || now.provider === "local" || usable(now)) return now;
    const provider = order.find((p) => usable({ provider: p }) && first(job, p));
    return provider ? { provider, model: first(job, provider) } : now;
  };
  const speech: ProviderId[] = ["local", "openrouter", "openai", "mistral", "groq", "custom"];
  const text: ProviderId[] = ["chatgpt", "openrouter", "anthropic", "openai", "gemini", "mistral"];
  for (const job of SPEECH) assign(s, job, choose(job, doing(s, job), speech));
  for (const job of TEXT) assign(s, job, choose(job, doing(s, job), text));
}

// Models on this computer (src-tauri/src/local/catalogue.rs) ----------------------------------

/** What each of them is good for, in a few words. Its name says that to nobody. */
const LOCAL: Record<string, string> = {
  "whisper-large-v3-turbo": "Accurate, where the graphics chip is strong",
  "cohere-transcribe-2-nano": `Accurate, and quick on any ${computer}`,
  "parakeet-ultra": "Fastest, for European languages",
  "whisper-small": "Smallest, but less accurate",
  "whisper-large-v3": "For difficult recordings",
};
export const localNote = (m: LocalModel, best?: LocalModel) => (m === best ? `Best for this ${computer}` : (LOCAL[m.id] ?? m.name));

/** The one to begin with, for somebody who speaks `language` ("auto" or a code). */
export function recommended({ models, chip }: Local, language: string): LocalModel | undefined {
  const spoken = language && language !== "auto" ? language : navigator.language.split("-")[0];
  const knows = (id: string) => models.find((m) => m.id === id && m.languages.includes(spoken));
  const order = chip?.strong ? ["whisper-large-v3-turbo"] : ["cohere-transcribe-2-nano", "parakeet-ultra", "whisper-small"];
  return order.map(knows).find(Boolean) ?? models.find((m) => m.id === "whisper-small");
}

/** "620 MB", "1.2 GB": the way a download is announced. Never cut in two at the end of a line. */
export function size(bytes: number): string {
  return bytes < 1e9 ? `${Math.round(bytes / 1e6)}\u00a0MB` : `${(bytes / 1e9).toFixed(1)}\u00a0GB`;
}

export const LANGUAGES: { code: string; name: string }[] = [
  { code: "auto", name: "Auto-detect" },
  { code: "en", name: "English" },
  { code: "tr", name: "Turkish" },
  { code: "de", name: "German" },
  { code: "fr", name: "French" },
  { code: "es", name: "Spanish" },
  { code: "it", name: "Italian" },
  { code: "pt", name: "Portuguese" },
  { code: "nl", name: "Dutch" },
  { code: "pl", name: "Polish" },
  { code: "ru", name: "Russian" },
  { code: "uk", name: "Ukrainian" },
  { code: "ar", name: "Arabic" },
  { code: "fa", name: "Persian" },
  { code: "he", name: "Hebrew" },
  { code: "hi", name: "Hindi" },
  { code: "bn", name: "Bengali" },
  { code: "ur", name: "Urdu" },
  { code: "zh", name: "Chinese" },
  { code: "ja", name: "Japanese" },
  { code: "ko", name: "Korean" },
  { code: "vi", name: "Vietnamese" },
  { code: "th", name: "Thai" },
  { code: "id", name: "Indonesian" },
  { code: "ms", name: "Malay" },
  { code: "tl", name: "Filipino" },
  { code: "sv", name: "Swedish" },
  { code: "no", name: "Norwegian" },
  { code: "da", name: "Danish" },
  { code: "fi", name: "Finnish" },
  { code: "cs", name: "Czech" },
  { code: "sk", name: "Slovak" },
  { code: "hu", name: "Hungarian" },
  { code: "ro", name: "Romanian" },
  { code: "bg", name: "Bulgarian" },
  { code: "el", name: "Greek" },
  { code: "sr", name: "Serbian" },
  { code: "hr", name: "Croatian" },
  { code: "ca", name: "Catalan" },
  { code: "az", name: "Azerbaijani" },
  { code: "kk", name: "Kazakh" },
  { code: "sw", name: "Swahili" },
];
