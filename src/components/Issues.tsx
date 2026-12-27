import { AnimatePresence, motion } from "motion/react";
import type { ReactNode } from "react";
import { api, type ModelRef } from "../lib/api";
import { useLocal, useStatus, useUpdate } from "../lib/live";
import { quick } from "../lib/move";
import { useNav } from "../lib/nav";
import { computer } from "../lib/platform";
import { useStore, useUsable } from "../lib/store";
import { Button, Link, Notice } from "./ui";

/** In the sidebar, when there is a newer version. */
export function UpdateNews() {
  const { update, installing, percent, install, failure } = useUpdate();
  return (
    <AnimatePresence initial={false}>
      {update && (
        <motion.div className="news" role="status" initial={{ opacity: 0, y: 12 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, transition: { duration: 0.1 } }} transition={quick}>
          <div>
            <b>OpenDictate {update.version}</b>
            <p>{failure ?? (installing ? (percent === null ? "Downloading…" : `Downloading, ${percent}%`) : <Link onClick={() => api.openUrl(update.url)}>What’s new</Link>)}</p>
          </div>
          {update.can_install && !installing && <Button onClick={install}>Update</Button>}
          {installing && <i style={{ width: `${percent ?? 0}%` }} />}
        </motion.div>
      )}
    </AnimatePresence>
  );
}

/** What stands in the way of the things a page is about, at the top of it. */
export function Issues({ page }: { page: "meetings" | "dictations" }) {
  const { settings, system, providers, refreshSystem, saveError } = useStore();
  const { go } = useNav();
  const usable = useUsable();
  const local = useLocal();
  const last = useStatus();

  const models = <Button onClick={() => go({ page: "settings", tab: "models" })}>Open settings</Button>;
  const list: { title: string; text?: ReactNode; action?: ReactNode }[] = [];
  /** Why a model can't be used, if it can't. */
  const missing = ({ provider, model }: ModelRef): string | null => {
    if (!provider || usable({ provider, model })) return null;
    if (provider !== "local") return `${providers.find((p) => p.id === provider)?.name ?? provider} isn’t set up.`;
    const m = local.find(model);
    if (!m) return "Its model isn’t known any more.";
    if (m.state === "missing") return m.problem ?? `${m.name} isn’t on this ${computer} yet.`;
    return m.state === "trying" ? `${m.name} is being tried out.` : `${m.name} is still being downloaded: ${Math.floor((m.done / m.size) * 100)}%.`;
  };
  const about = (title: string, model: ModelRef) => {
    const text = missing(model);
    if (text) list.push({ title, text, action: models });
    return !!text;
  };

  if (saveError) list.push({ title: "Your settings could not be saved", text: saveError });
  if (providers.length > 0) {
    if (page === "meetings") {
      const { stt, llm } = settings.meetings;
      if (!about("Meetings can be recorded, but not written down", stt)) about("Meetings are written down, but not summed up", llm);
    } else {
      const d = settings.dictation;
      if (!about("OpenDictate can’t write down what you say yet", d.stt) && d.polish) about("What you say isn’t cleaned up", d.polish_model);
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
      const shortcuts = <Button onClick={() => go({ page: "settings", tab: "dictation" })}>Open settings</Button>;
      list.push({ title: "The shortcuts don’t work", text: system.hotkeys.message, action: env.os === "linux" && !env.input_access ? general : shortcuts });
    }
    if (last?.phase === "error" && last.retryable)
      list.push({ title: "Your last recording was kept, but not written down", text: last.message, action: <Button onClick={() => api.trigger("retry")}>Try again</Button> });
  }

  return list.map((i) => (
    <Notice key={i.title} title={i.title} action={i.action}>
      {i.text}
    </Notice>
  ));
}
