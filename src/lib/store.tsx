import { createContext, useCallback, useContext, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { api, errorText, meetings, useEvent, type LocalTask, type ModelRef, type ProviderInfo, type Settings, type SystemStatus, type Template } from "./api";
import { useLeaving } from "./leaving";
import { useChatGpt, useLocal } from "./live";
import { setTheme } from "./theme";

interface Store {
  settings: Settings;
  /** Mutates a draft copy and autosaves shortly after. */
  update: (fn: (draft: Settings) => void) => void;
  system: SystemStatus | null;
  refreshSystem: () => Promise<void>;
  providers: ProviderInfo[];
  saveError: string | null;
}

const Ctx = createContext<Store | null>(null);

export function StoreProvider({ children, fallback }: { children: ReactNode; fallback: ReactNode }) {
  const [settings, setSettings] = useState<Settings | null>(null);
  const [system, setSystem] = useState<SystemStatus | null>(null);
  const [providers, setProviders] = useState<ProviderInfo[]>([]);
  const [saveError, setSaveError] = useState<string | null>(null);
  const timer = useRef<number | undefined>(undefined);
  const latest = useRef<Settings | null>(null);

  const refreshSystem = useCallback(async () => {
    try {
      setSystem(await api.systemStatus());
    } catch (e) {
      console.error(e);
    }
  }, []);

  useEffect(() => {
    api.getSettings().then((s) => {
      latest.current = s;
      setSettings(s);
    });
    api.providers().then(setProviders);
    refreshSystem();
    const id = window.setInterval(refreshSystem, 5000);
    return () => window.clearInterval(id);
  }, [refreshSystem]);

  useEvent<Settings>("od://settings", (s) => {
    // Another window (or a reset) changed settings.
    if (timer.current === undefined) {
      latest.current = s;
      setSettings(s);
    }
  });

  // A model has arrived on this computer and is used from now on. The backend has saved that; what
  // waits here to be saved must not undo it.
  useEvent<[LocalTask[], ModelRef]>("od://chosen", ([tasks, model]) => {
    if (!latest.current) return;
    const draft = structuredClone(latest.current);
    if (tasks.includes("dictation")) draft.dictation.stt = model;
    if (tasks.includes("meetings")) draft.meetings.stt = model;
    latest.current = draft;
    setSettings(draft);
  });

  const save = useCallback(async () => {
    window.clearTimeout(timer.current);
    timer.current = undefined;
    try {
      await api.saveSettings(latest.current!);
      setSaveError(null);
      refreshSystem();
    } catch (e) {
      setSaveError(errorText(e));
    }
  }, [refreshSystem]);

  const update = useCallback(
    (fn: (draft: Settings) => void) => {
      const base = latest.current;
      if (!base) return;
      const draft = structuredClone(base);
      fn(draft);
      latest.current = draft;
      setSettings(draft);
      window.clearTimeout(timer.current);
      timer.current = window.setTimeout(save, 350);
    },
    [save],
  );
  useLeaving(() => timer.current !== undefined && save());

  const theme = settings?.general.theme;
  useLayoutEffect(() => {
    if (theme) setTheme(theme);
  }, [theme]);

  if (!settings) return <>{fallback}</>;
  return <Ctx.Provider value={{ settings, update, system, refreshSystem, providers, saveError }}>{children}</Ctx.Provider>;
}

export function useStore(): Store {
  const s = useContext(Ctx);
  if (!s) throw new Error("useStore outside StoreProvider");
  return s;
}

export function providerName(providers: ProviderInfo[], id: string) {
  return providers.find((p) => p.id === id)?.name ?? id;
}

/** Whether a model can be used: there is a key, a sign-in or a server for it, or it is on this computer. */
export function useUsable(): (model: Partial<ModelRef>) => boolean {
  const { settings, providers } = useStore();
  const chatgpt = useChatGpt();
  const local = useLocal();
  return ({ provider: id, model }) => {
    if (!id) return false;
    if (id === "local") return model ? local.find(model)?.state === "here" : local.models.some((m) => m.kind === "speech" && m.state === "here");
    if (id === "chatgpt") return chatgpt?.access === "ready";
    const own = settings.providers[id];
    if (id === "custom") return own.base_url.trim().length > 0;
    // As long as it isn't known whether it needs a key, it does.
    return providers.find((p) => p.id === id)?.needs_key === false || own.api_key.trim().length > 0;
  };
}

let kinds: Template[] = [];
/** The kinds of meeting there are: those that come with OpenDictate, and the user's own. */
export function useTemplates(): Template[] {
  const own = JSON.stringify(useStore().settings.meetings.templates);
  const [all, set] = useState(kinds);
  useEffect(() => {
    let live = true;
    const ask = () => meetings.templates().then((t) => ((kinds = t), live && set(t)), console.error);
    // They are saved a moment after they were changed.
    const wait = window.setTimeout(ask, kinds.length ? 600 : 0);
    return () => {
      live = false;
      window.clearTimeout(wait);
    };
  }, [own]);
  return all;
}
