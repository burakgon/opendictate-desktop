import { createContext, useCallback, useContext, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { api, errorText, useEvent, type ProviderId, type ProviderInfo, type Settings, type SystemStatus } from "./api";
import { useChatGpt } from "./live";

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

  const update = useCallback(
    (fn: (draft: Settings) => void) => {
      const base = latest.current;
      if (!base) return;
      const draft = structuredClone(base);
      fn(draft);
      latest.current = draft;
      setSettings(draft);
      window.clearTimeout(timer.current);
      timer.current = window.setTimeout(async () => {
        timer.current = undefined;
        try {
          await api.saveSettings(latest.current!);
          setSaveError(null);
          refreshSystem();
        } catch (e) {
          setSaveError(errorText(e));
        }
      }, 350);
    },
    [refreshSystem],
  );

  const theme = settings?.general.theme;
  useLayoutEffect(() => {
    if (theme) document.documentElement.dataset.theme = theme;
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

/** Whether there is a key, a sign-in or a server to use this provider with. */
export function useUsable(): (id: ProviderId) => boolean {
  const { settings, providers } = useStore();
  const chatgpt = useChatGpt();
  return (id) => {
    if (id === "chatgpt") return chatgpt?.access === "ready";
    const own = settings.providers[id];
    if (id === "custom") return own.base_url.trim().length > 0;
    return !providers.find((p) => p.id === id)?.needs_key || own.api_key.trim().length > 0;
  };
}
