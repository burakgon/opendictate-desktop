import { createContext, useCallback, useContext, useMemo, useRef, useState, type ReactNode } from "react";

export type Tab = "dictation" | "commands" | "meetings" | "models" | "general";

export type Route =
  | { page: "meetings" }
  /** `line`: a line of the transcript to show. */
  | { page: "meeting"; id: string; line?: number }
  | { page: "dictations" }
  | { page: "settings"; tab: Tab };

interface Nav {
  route: Route;
  /** `instead`: the page the user is on isn't there any more; Back doesn't lead to it. */
  go: (to: Route, instead?: boolean) => void;
  /** To the page the user came from, or the one above this one. */
  back: () => void;
}

const Ctx = createContext<Nav | null>(null);

/** Pages by the names the tray menu, the command line and older versions use. */
export function routeOf(name: string): Route | null {
  switch (name) {
    case "home":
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
    case "general":
      return { page: "settings", tab: "general" };
    case "meeting-settings":
      return { page: "settings", tab: "meetings" };
    case "dictation":
    case "commands":
      return { page: "settings", tab: name };
    default:
      return name.startsWith("meeting/") ? { page: "meeting", id: name.slice(8) } : null;
  }
}

export function NavProvider({ children }: { children: ReactNode }) {
  const [route, setRoute] = useState<Route>(() => routeOf(window.location.hash.slice(1)) ?? { page: "meetings" });
  const before = useRef<Route[]>([]);
  const current = useRef(route);
  current.current = route;

  const go = useCallback((to: Route, instead?: boolean) => {
    const same = JSON.stringify(to) === JSON.stringify(current.current);
    if (!instead && !same) before.current = [...before.current.slice(-20), current.current];
    setRoute(to);
  }, []);
  const back = useCallback(() => {
    setRoute(before.current.pop() ?? { page: "meetings" });
  }, []);
  const value = useMemo(() => ({ route, go, back }), [route, go, back]);
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}

export function useNav(): Nav {
  const n = useContext(Ctx);
  if (!n) throw new Error("useNav outside NavProvider");
  return n;
}
