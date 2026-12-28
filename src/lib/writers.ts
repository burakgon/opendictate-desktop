// Giving a service its work.

import { api, type Account, type ProviderConfig, type Settings } from "./api";
import { assign, doing, firstModel, fitModels, SPEECH, type Job } from "./catalog";
import { useLocal } from "./live";
import type { Kind } from "./services";
import { useStore, useUsable } from "./store";

/** Has a service write all texts. Of those without a suggestion of ours, it is asked what they
 *  have. `own`: its key, while that isn't saved yet. */
export async function writeWith(id: Account, own?: ProviderConfig): Promise<(s: Settings) => void> {
  const known = firstModel("command", id) ? [] : await api.listModels(id, "llm", own).catch(() => []);
  const good = [/gpt-oss-120b/, /llama-3\.3-70b/, /gpt-oss/, /llama|qwen|mistral|gemma|kimi/];
  const some = good.map((g) => known.find((m) => g.test(m.id))).find(Boolean)?.id ?? known[0]?.id;
  const quick = firstModel("command", id) || some;
  const thorough = firstModel("meeting_text", id) || some;
  return (s) => {
    if (quick) s.dictation.polish_model = s.command.llm = { provider: id, model: quick };
    if (thorough) s.meetings.llm = { provider: id, model: thorough };
  };
}

/** Has a service turn all speech into text. A server of the user's own is asked what it has. */
async function hearWith(id: Account, own?: ProviderConfig): Promise<(s: Settings) => void> {
  const known = id === "custom" ? await api.listModels(id, "stt", own).catch(() => []) : [];
  const good = [/large-v3-turbo/, /large-v3/, /whisper/, /transcri|parakeet|voxtral|canary/];
  const some = good.map((g) => known.find((m) => g.test(m.id.toLowerCase()))).find(Boolean)?.id;
  return (s) => {
    s.dictation.stt = { provider: id, model: some ?? firstModel("dictation", id) };
    s.meetings.stt = { provider: id, model: some ?? firstModel("meeting_speech", id) };
  };
}

/** Connects a service, or only gives it something to do: all speech, or all texts. */
export function useGive() {
  const { settings, update } = useStore();
  const usable = useUsable();
  const local = useLocal();
  return async (id: Account, kind: Kind, own?: ProviderConfig) => {
    const give = await (kind === "speech" ? hearWith : writeWith)(id, own ?? (id === "chatgpt" ? undefined : settings.providers[id]));
    update((s) => {
      if (own) s.providers[id] = own;
      give(s);
      // Whatever had nobody to do it is done from now on.
      fitModels(s, (m) => m.provider === id || usable(m), local);
    });
  };
}

/** The same for one job alone: whoever chooses who tidies up doesn't choose who sums up meetings. */
export function useGiveOne() {
  const { settings, update } = useStore();
  const usable = useUsable();
  const local = useLocal();
  return async (id: Account, job: Job, own?: ProviderConfig) => {
    const give = await (SPEECH.includes(job) ? hearWith : writeWith)(id, own ?? (id === "chatgpt" ? undefined : settings.providers[id]));
    update((s) => {
      if (own) s.providers[id] = own;
      const all = structuredClone(s);
      give(all);
      assign(s, job, doing(all, job));
      if (job === "polish") s.dictation.polish = true;
      fitModels(s, (m) => m.provider === id || usable(m), local);
    });
  };
}

/** Whether what is said becomes clean text. That is asked for, but it also takes a model. */
export const cleansUp = (s: Settings) => s.dictation.polish && !!s.dictation.polish_model.provider;

/** The models that write. */
export const writing = (s: Settings) => [s.dictation.polish_model, s.command.llm, s.meetings.llm];
