// How dictations, meetings and commands are done, step by step, in the order in which it happens. What can be chosen about a step
// is with that step. The rows are made like those of the settings (pages/settings/parts.tsx), and the search finds them here.

import type { ReactNode } from "react";
import { percent, taskOf, thinks, useModelName } from "../../components/ModelPicker";
import { Logo, makerOf } from "../../components/logos";
import { full, Moon, upTo, writes } from "../../components/Moon";
import type { LocalModel, ModelRef, Reasoning } from "../../lib/api";
import { doing, levelOf, type Job } from "../../lib/catalog";
import type { Place } from "../../lib/how";
import { useChatGpt, useLocal } from "../../lib/live";
import { computer } from "../../lib/platform";
import { serviceOf } from "../../lib/services";
import { useStore, useUsable } from "../../lib/store";
import type { CardOf, Of, World } from "../settings/parts";

/** The rest of it is said by whoever does it: "Writes it down", and below that the model. */
export interface Step {
  id: string;
  /** What happens. */
  does: Of<string>;
  /** What its own page is called, where that says too little. */
  title?: string;
  /** A model does it. */
  job?: Job;
  /** What that model is called on the page itself, for those that matter most there (components/Byline.tsx). No two pages have
   *  the same: each of them has a choice of its own. */
  called?: string;
  /** Its picture, where none does. */
  sign?: ReactNode;
  /** The end of the sentence, where none does: "Types it", "where your cursor is". */
  says?: (w: World & { microphone: string }) => string;
  /** It can be left out. */
  on?: (w: World) => boolean;
  turn?: (w: World, on: boolean) => void;
  /** What it is good for, for those who look closer. */
  about?: string;
  /** What can be chosen, besides the model. */
  cards?: CardOf[];
  /** Below it, in the panel itself. */
  when?: (w: World) => boolean;
}
export interface Way {
  of: Place;
  title: string;
  steps: Step[];
}

/** Where a voice goes is said by whoever hears it, and where the text goes by whoever writes. It has to be true at any time. */
export function goes({ settings, usable }: World, of: Place): string {
  const who = (job: Job) => {
    const model = doing(settings, job);
    return usable(model) ? model.provider : "";
  };
  const voice = who(of === "meetings" ? "meeting_speech" : "dictation");
  const text = of === "home" && !settings.dictation.polish ? "" : who(of === "home" ? "polish" : of === "meetings" ? "meeting_text" : "command");
  const [said, words] = of === "meetings" ? ["What is said", "the transcript"] : ["Your voice", "the text"];
  if (!voice) return "";
  if (voice === "local") return text ? `${said} stays on this ${computer}. Only ${words} goes to ${nameOf(text)}.` : `Nothing leaves this ${computer}.`;
  if (!text) return `${said} goes to ${nameOf(voice)}.`;
  if (voice === text) return `${said} and ${words} go to ${nameOf(voice)}.`;
  // Commands are heard by whoever hears dictations.
  if (of === "commands") return `${said} goes to ${nameOf(voice)}, as in dictation. The text goes to ${nameOf(text)}.`;
  return `${said} goes to ${nameOf(voice)}, ${words} to ${nameOf(text)}.`;
}
export const nameOf = (id: string) => (id === "local" ? `this ${computer}` : id === "custom" ? "your own server" : (serviceOf(id)?.name ?? id));

/** What it does about thinking, in a few words. */
const THINKS: Record<"polish" | "command" | "meeting_text", Record<Reasoning, string>> = {
  polish: { off: "Types at once", low: "Thinks briefly first", medium: "You wait a little", high: "You wait longest", default: "As the model likes" },
  command: { off: "Answers at once", low: "Thinks briefly first", medium: "You wait a little", high: "You wait longest", default: "As the model likes" },
  meeting_text: { off: "Sums up at once", low: "Thinks briefly first", medium: "Takes its time", high: "Takes longest, uses most", default: "As the model likes" },
};
export const thinksHow = (job: Job, level: Reasoning) => THINKS[job as keyof typeof THINKS][level];

export interface Doer {
  model: ModelRef;
  /** What it is called, or nothing where there is none. Whoever is on their way was chosen: it is their name, already. */
  name: string;
  /** It can do its work. */
  works: boolean;
  level: Reasoning | null;
  /** It can be told how much to think. */
  can: boolean;
  /** One on its way, which will do it from then on. */
  coming?: LocalModel;
  /** What there is to know about it at the moment. */
  note: string;
  wrong?: boolean;
  /** What puts it right: another go at the service it is from, or the download. */
  fix?: string;
}
const NOBODY: Partial<Record<Job, string>> = {
  polish: "Until then it is typed as it was heard.",
  command: "Then you can change text by saying how.",
  meeting_text: "Meetings are written down, but not summed up.",
};
/** Who does something, and what keeps them from it. */
export function useDoer(): (job: Job) => Doer {
  const { settings } = useStore();
  const usable = useUsable();
  const local = useLocal();
  const status = useChatGpt();
  const name = useModelName();
  return (job) => {
    const model = doing(settings, job);
    const task = taskOf(job);
    const works = usable(model);
    const coming = local.models.find((m) => m.kind === "speech" && (m.state === "coming" || m.state === "trying") && ((task && m.tasks.includes(task)) || (model.provider === "local" && model.model === m.id)));
    const its: Doer = { model, name: model.provider ? name(job, model) : "", works, level: levelOf(settings, job), can: thinks(model), coming, note: "" };
    if (coming) {
      const till = works && its.name !== coming.name ? ` Until then ${its.name} does it.` : "";
      return { ...its, name: coming.name, note: `${coming.state === "trying" ? "Being tried out." : `${percent(coming)} is here.`}${till}` };
    }
    if (works) return its;
    if (!model.provider) return { ...its, note: NOBODY[job] ?? "" };
    const [why, fix] =
      model.provider === "local"
        ? [`It isn’t on this ${computer} yet.`, "Download"]
        : model.provider === "chatgpt"
          ? [status?.access === "plan_off" ? "OpenDictate may not use your plan yet." : "You are not signed in.", "Sign in"]
          : model.provider === "custom"
            ? ["The address of your server is missing.", "Add it"]
            : [`There is no key for ${nameOf(model.provider)} yet.`, "Add it"];
    return { ...its, note: why, wrong: true, fix };
  };
}

/** Whose model it is: of whoever made it, of this computer, or of nobody. Through whom it goes is said below, in words. One that
 *  can't do its work is marked. */
export function Sign({ by, size }: { by: Doer; size: number }) {
  const rows = size < 26 ? 6 : 9;
  if (by.coming) {
    const trying = by.coming.state === "trying";
    const part = by.coming.done / by.coming.size;
    return <Moon tile size={size} rows={rows} goal={trying ? writes() : upTo(part)} of={trying ? "trying" : part} live={trying} step={0} />;
  }
  if (!by.model.provider) return <i className="nobody" style={{ width: size, height: size }} />;
  return (
    <>
      {by.model.provider === "local" ? <Moon tile size={size} rows={rows} goal={full()} of="full" step={0} /> : <Logo of={makerOf(by.model)} size={size} lit />}
      {by.wrong && <i className="needs-you" />}
    </>
  );
}
