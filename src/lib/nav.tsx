import { createContext, useCallback, useContext, useMemo, useRef, useState, type ReactNode } from "react";

export type Tab = "general" | "models" | "dictation" | "commands" | "meetings" | "microphone" | "about";
/** The pages of the settings, in the order they are listed. */
export const TABS: { id: Tab; name: string }[] = [
  { id: "general", name: "General" },
  { id: "models", name: "Speech and AI" },
  { id: "dictation", name: "Dictation" },
  { id: "commands", name: "Commands" },
  { id: "meetings", name: "Meetings" },
  { id: "microphone", name: "Microphone" },
  { id: "about", name: "About" },
];

export type Route =
  /** Where the window opens: the dictations or the meetings, whichever was looked at last. */
  | { page: "home" }
  /** The meeting that was looked at last, or how to record the first one. */
  | { page: "meetings" }
  /** `line`: a line of the transcript to show. */
  | { page: "meeting"; id: string; line?: number }
  /** `find`: what to look for in them. */
  | { page: "dictations"; find?: string }
  /** `find`: a setting to point at. */
  | { page: "settings"; tab: Tab; find?: string };

interface Nav {
  route: Route;
  /** `instead`: the page the user is on isn't there any more; Back doesn't lead to it. */
  go: (to: Route, instead?: boolean) => void;
  /** To the page the user came from. */
  back: () => void;
  /** Out of the settings, however many of their pages were looked at. */
  leave: () => void;
}

const Ctx = createContext<Nav | null>(null);

/** The page of the settings that was open last. */
let tab: Tab = "general";

/** Pages by the names the tray menu, the command line and older versions use. */
export function routeOf(name: string): Route | null {
  switch (name) {
    case "home":
      return { page: "home" };
    case "library":
    case "meetings":
      return { page: "meetings" };
    case "history":
    case "dictations":
      return { page: "dictations" };
    case "providers":
    case "models":
      return { page: "settings", tab: "models" };
    case "settings":
      return { page: "settings", tab };
    case "meeting-settings":
      return { page: "settings", tab: "meetings" };
    case "shortcuts":
      return { page: "settings", tab: "dictation" };
    case "microphone":
    case "dictation":
    case "commands":
    case "general":
    case "about":
      return { page: "settings", tab: name };
    default:
      return name.startsWith("meeting/") ? { page: "meeting", id: name.slice(8) } : null;
  }
}

export function NavProvider({ children }: { children: ReactNode }) {
  const [route, setRoute] = useState<Route>(() => routeOf(window.location.hash.slice(1)) ?? { page: "home" });
  const before = useRef<Route[]>([]);
  const current = useRef(route);
  current.current = route;

  const go = useCallback((to: Route, instead?: boolean) => {
    const same = JSON.stringify(to) === JSON.stringify(current.current);
    if (!instead && !same) before.current = [...before.current.slice(-20), current.current];
    if (to.page === "settings") tab = to.tab;
    setRoute(to);
  }, []);
  const back = useCallback(() => {
    setRoute(before.current.pop() ?? { page: "home" });
  }, []);
  const leave = useCallback(() => {
    while (before.current[before.current.length - 1]?.page === "settings") before.current.pop();
    back();
  }, [back]);
  const value = useMemo(() => ({ route, go, back, leave }), [route, go, back, leave]);
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}

export function useNav(): Nav {
  const n = useContext(Ctx);
  if (!n) throw new Error("useNav outside NavProvider");
  return n;
}
