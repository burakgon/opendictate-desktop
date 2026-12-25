import { api, type Account, type Settings } from "./api";
import { firstModel } from "./catalog";

/** Has a provider write all texts. Of those without a suggestion of ours, it is asked what they
 *  have. */
export async function writeWith(id: Exclude<Account, "chatgpt">): Promise<(s: Settings) => void> {
  const known = firstModel("command", id) ? [] : await api.listModels(id, "llm").catch(() => []);
  const good = [/gpt-oss-120b/, /llama-3\.3-70b/, /gpt-oss/, /llama|qwen|mistral|gemma|kimi/];
  const some = good.map((g) => known.find((m) => g.test(m.id))).find(Boolean)?.id ?? known[0]?.id;
  const quick = firstModel("command", id) || some;
  const thorough = firstModel("meeting_text", id) || some;
  return (s) => {
    if (quick) s.dictation.polish_model = s.command.llm = { provider: id, model: quick };
    if (thorough) s.meetings.llm = { provider: id, model: thorough };
  };
}

/** Whether what is said becomes clean text. That is asked for, but it also takes a model. */
export const cleansUp = (s: Settings) => s.dictation.polish && !!s.dictation.polish_model.provider;

/** The models that write. */
export const writing = (s: Settings) => [s.dictation.polish_model, s.command.llm, s.meetings.llm];
