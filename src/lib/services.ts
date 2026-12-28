// What there is to say about the online services. Which models are worth having there is in catalog.ts.

import type { Account } from "./api";

export type Kind = "speech" | "text";
export interface Service {
  id: Account;
  name: string;
  /** Where there is little room. */
  short?: string;
  /** What it does: in two or three words, in a few more, and in a sentence for those who have to choose. */
  speech?: { few: string; about: string; more: string };
  text?: { few: string; about: string; more: string };
}

/** In the order in which they are shown. */
export const SERVICES: Service[] = [
  { id: "chatgpt", name: "ChatGPT", text: { few: "With your plan", about: "A Plus or Pro plan is all you need", more: "" } },
  {
    id: "openrouter",
    name: "OpenRouter",
    speech: { few: "Many models, one key", about: "GPT Transcribe, Voxtral and many others, with one key", more: "One key for nearly all models. An hour of meetings costs about ten cents." },
    text: { few: "Many models, one key", about: "Claude, GPT, Gemini and many others, with one key", more: "One key for nearly all models: Claude, GPT, Gemini and many others." },
  },
  { id: "anthropic", name: "Anthropic", text: { few: "Claude", about: "Claude Haiku, Sonnet and Opus", more: "Claude Haiku, Sonnet and Opus, with a key from Anthropic." } },
  {
    id: "openai",
    name: "OpenAI",
    speech: { few: "Accurate and quick", about: "GPT Transcribe, accurate and quick", more: "GPT Transcribe, accurate and quick. Billed separately from ChatGPT." },
    text: { few: "GPT-6", about: "GPT-6, billed separately from ChatGPT", more: "GPT-6 with a key. It is billed separately from ChatGPT." },
  },
  { id: "gemini", name: "Google Gemini", short: "Gemini", text: { few: "Flash and Flash Lite", about: "Gemini Flash and Flash Lite", more: "Gemini Flash and Flash Lite, with a key from Google AI Studio." } },
  {
    id: "groq",
    name: "Groq",
    speech: { few: "Free to begin with", about: "Whisper, very quick, with a free allowance", more: "Whisper, very quick, with a free allowance. In meetings it doesn’t tell voices apart." },
    text: { few: "Open models, quick", about: "Open models, very quick", more: "Open models, very quick, with a free allowance." },
  },
  {
    id: "mistral",
    name: "Mistral",
    speech: { few: "From Europe", about: "Voxtral, from Europe", more: "Voxtral, from Europe. In meetings it tells voices apart." },
    text: { few: "From Europe", about: "Mistral Small and Large, from Europe", more: "Mistral Small and Large, from Europe." },
  },
  {
    id: "custom",
    name: "Your own server",
    short: "Own server",
    speech: { few: "LocalAI, whisper.cpp", about: "LocalAI, whisper.cpp and the like", more: "On this computer or in your network: LocalAI, whisper.cpp and the like." },
    text: { few: "Ollama, LM Studio", about: "Ollama, LM Studio, vLLM and the like", more: "On this computer or in your network: Ollama, LM Studio, vLLM and the like." },
  },
];
export const serviceOf = (id: string) => SERVICES.find((s) => s.id === id);
export const servicesFor = (kind: Kind) => SERVICES.filter((s) => s[kind]);
