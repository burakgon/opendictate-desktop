import { AnimatePresence, motion } from "motion/react";
import type { ReactNode } from "react";
import { api, type ModelRef } from "../lib/api";
import { useLocal, useStatus } from "../lib/live";
import { soft } from "../lib/move";
import { openHow } from "../lib/how";
import { useNav } from "../lib/nav";
import { computer } from "../lib/platform";
import { useStore, useUsable } from "../lib/store";
import { percent } from "./ModelPicker";
import { Moon, upTo, writes } from "./Moon";
import { Button, Notice } from "./ui";

/** What stands in the way of the things a page is about, at the top of it. */
export function Issues({ page }: { page: "meetings" | "dictations" }) {
  const { settings, system, providers, refreshSystem, saveError } = useStore();
  const { go } = useNav();
  const usable = useUsable();
  const local = useLocal();
  const last = useStatus();

  /** It is put right where it is chosen: the panel comes out of the button. */
  const models = (step: string) => <Button onClick={(e) => openHow(page === "meetings" ? "meetings" : "home", { step, from: e.currentTarget })}>Choose another</Button>;
  const list: { id?: string; title: ReactNode; text?: ReactNode; action?: ReactNode; sign?: ReactNode }[] = [];
  /** Why a model can't be used, if it can't. */
  const missing = ({ provider, model }: ModelRef): string | null => {
    if (!provider || usable({ provider, model })) return null;
    if (provider !== "local") return `${providers.find((p) => p.id === provider)?.name ?? provider} isn’t set up.`;
    const m = local.find(model);
    return m ? (m.problem ?? `${m.name} isn’t on this ${computer} yet.`) : "Its model isn’t known any more.";
  };
  const about = (step: string, title: string, model: ModelRef, soon?: string) => {
    // What is on its way isn't trouble.
    const m = model.provider === "local" ? local.find(model.model) : undefined;
    if (soon && (m?.state === "coming" || m?.state === "trying")) {
      const part = m.state === "trying" ? 1 : m.done / m.size;
      list.push({
        id: "soon",
        title: (
          <>
            Getting ready
            {/* Not read out with every percent. */}
            {m.state === "coming" && <span aria-hidden="true">, {percent(m)}</span>}
          </>
        ),
        text: soon,
        sign: <Moon size={24} rows={7} goal={m.state === "trying" ? writes() : upTo(part)} of={part} live={m.state === "trying"} step={0} />,
      });
      return true;
    }
    const text = missing(model);
    if (text) list.push({ title, text, action: models(step) });
    return !!text;
  };

  if (saveError) list.push({ title: "Your settings could not be saved", text: saveError });
  if (providers.length > 0) {
    if (page === "meetings") {
      const { stt, llm } = settings.meetings;
      if (!about("writes", "Meetings can be recorded, but not written down", stt, "You can record already. It is written down when the download is done.")) about("sums", "Meetings are written down, but not summed up", llm);
    } else {
      const d = settings.dictation;
      if (!about("writes", "OpenDictate can’t write down what you say yet", d.stt, "You can dictate as soon as the download is done.") && d.polish) about("tidies", "What you say isn’t tidied up", d.polish_model);
    }
  }
  if (page === "dictations" && system) {
    const env = system.environment;
    const general = <Button onClick={() => go({ page: "settings", tab: "general" })}>Open settings</Button>;
    if (env.os === "macos" && !env.accessibility)
      list.push({
        title: "OpenDictate may not type into other apps yet",
        text: "What you say is only copied.",
        action: <Button onClick={() => api.requestPermission("accessibility").then(refreshSystem)}>Allow…</Button>,
      });
    else if (!system.injection_ok) list.push({ title: "OpenDictate can’t type into other apps yet", action: general });
    if (!system.hotkeys.ok) {
      // On Linux it is mostly the permission to read the keyboard, which is given under General.
      const shortcuts = <Button onClick={() => go({ page: "settings", tab: "keys" })}>Open settings</Button>;
      list.push({ title: "The shortcuts don’t work", text: system.hotkeys.message, action: env.os === "linux" && !env.input_access ? general : shortcuts });
    }
    if (last?.phase === "error" && last.retryable)
      list.push({ title: "Your last recording was kept, but not written down", text: last.message, action: <Button onClick={() => api.trigger("retry")}>Try again</Button> });
  }

  return (
    <AnimatePresence initial={false}>
      {list.map((i) => (
        <motion.div key={i.id ?? String(i.title)} className="issue" initial={{ height: 0, opacity: 0 }} animate={{ height: "auto", opacity: 1 }} exit={{ height: 0, opacity: 0 }} transition={soft}>
          <Notice title={i.title} action={i.action} sign={i.sign}>
            {i.text}
          </Notice>
        </motion.div>
      ))}
    </AnimatePresence>
  );
}
