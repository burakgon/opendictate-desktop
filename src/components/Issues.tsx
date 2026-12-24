import { openUrl } from "@tauri-apps/plugin-opener";
import { useEffect, useState, type ReactNode } from "react";
import { api, errorText, useEvent, type ProviderId, type Status, type UpdateInfo, type UpdateProgress } from "../lib/api";
import { useNav } from "../lib/nav";
import { useStore, useUsable } from "../lib/store";
import { Button, Entry, Notice } from "./ui";

/** The update OpenDictate knows about, and installing it. */
export function useUpdate() {
  const [update, setUpdate] = useState<UpdateInfo | null>(null);
  const [progress, setProgress] = useState<UpdateProgress | null>(null);
  const [installing, setInstalling] = useState(false);
  // Why the last attempt to install it failed.
  const [failure, setFailure] = useState<string | null>(null);
  useEffect(() => {
    api.updateInfo().then(setUpdate);
  }, []);
  useEvent<UpdateInfo>("od://update", setUpdate);
  useEvent<UpdateProgress>("od://update-progress", setProgress);

  const percent = progress?.total ? Math.min(100, Math.round((progress.downloaded / progress.total) * 100)) : null;
  const install = async () => {
    setInstalling(true);
    setFailure(null);
    try {
      await api.installUpdate(); // OpenDictate restarts when this succeeds
    } catch (e) {
      setFailure(errorText(e));
      setInstalling(false);
      setProgress(null);
    }
  };
  return { update, setUpdate, installing, percent, install, failure };
}

function UpdateNotice() {
  const { update, installing, percent, install, failure } = useUpdate();
  if (!update) return null;
  return (
    <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
      <div className="flex-1">
        {installing ? `Downloading OpenDictate ${update.version}${percent === null ? "…" : `, ${percent}%`}` : `OpenDictate ${update.version} is available.`}
        {failure && <div className="text-amber">{failure}</div>}
      </div>
      <Button onClick={() => openUrl(update.url)}>What’s new</Button>
      {update.can_install && (
        <Button primary busy={installing} onClick={install}>
          Update and restart
        </Button>
      )}
    </div>
  );
}

/** What stands in the way of the things a page is about, at the top of it. */
export function Issues({ page }: { page: "meetings" | "dictations" }) {
  const { settings, system, providers, refreshSystem, saveError } = useStore();
  const { go } = useNav();
  const usable = useUsable();
  const [last, setLast] = useState<Status | null>(null);
  useEffect(() => void api.lastStatus().then(setLast), []);
  useEvent<Status>("od://status", setLast);

  const name = (id: ProviderId) => providers.find((p) => p.id === id)?.name ?? id;
  const models = <Button onClick={() => go({ page: "settings", tab: "models" })}>Open Models</Button>;
  const list: { text: ReactNode; action?: ReactNode }[] = [];

  if (saveError) list.push({ text: `Your settings could not be saved: ${saveError}` });
  if (providers.length > 0) {
    if (page === "meetings") {
      const { stt, llm } = settings.meetings;
      if (!usable(stt.provider)) list.push({ text: `Meetings can be recorded, but not written down: ${name(stt.provider)} isn’t set up.`, action: models });
      else if (!usable(llm.provider)) list.push({ text: `Meetings are written down, but not summed up: ${name(llm.provider)} isn’t set up.`, action: models });
    } else {
      const d = settings.dictation;
      if (!usable(d.stt.provider)) list.push({ text: `OpenDictate can’t write down what you say yet: ${name(d.stt.provider)} isn’t set up.`, action: models });
      else if (d.polish && !usable(d.polish_model.provider))
        list.push({ text: `What you say isn’t cleaned up: ${name(d.polish_model.provider)} isn’t set up.`, action: models });
    }
  }
  if (page === "dictations" && system) {
    const env = system.environment;
    if (env.os === "macos" && !env.accessibility)
      list.push({
        text: "OpenDictate may not type into other apps yet, so what you say is only copied.",
        action: <Button onClick={() => api.requestPermission("accessibility").then(refreshSystem)}>Allow…</Button>,
      });
    else if (!system.injection_ok)
      list.push({ text: "OpenDictate can’t type into other apps yet.", action: <Button onClick={() => go({ page: "settings", tab: "general" })}>Open settings</Button> });
    if (!system.hotkeys.ok)
      list.push({ text: `The shortcuts don’t work: ${system.hotkeys.message}`, action: <Button onClick={() => go({ page: "settings", tab: "general" })}>Open settings</Button> });
    if (last?.phase === "error" && last.retryable)
      list.push({ text: `Your last recording was kept, but not written down: ${last.message}`, action: <Button onClick={() => api.trigger("retry")}>Try again</Button> });
  }

  return (
    <Entry>
      <div className="flex flex-col gap-3 pb-5 empty:hidden">
        <UpdateNotice />
        {list.map((i, n) => (
          <Notice key={n} action={i.action}>
            {i.text}
          </Notice>
        ))}
      </div>
    </Entry>
  );
}
