import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { openHow } from "./how";

/** The settings are a window of their own. These are its pages, in the order they are listed. What belongs to one kind of work
 *  isn't there: it is on the page of that work (src/pages/how). */
export type Tab = "general" | "keys" | "accounts" | "about";
export const TABS: { id: Tab; name: string }[] = [
  { id: "general", name: "General" },
  { id: "keys", name: "Shortcuts" },
  { id: "accounts", name: "Accounts" },
  { id: "about", name: "About" },
];

/** How its work is done is shown on it, too: a step, and in it something to point at. */
interface Shows {
  how?: { step?: string; find?: string };
}
export type Route =
  /** Where the window opens: the key, and everything that was said. `find`: only what fits to it. */
  | ({ page: "home"; find?: string } & Shows)
  | ({ page: "meetings" } & Shows)
  /** `line`: a line of the transcript to show. */
  | { page: "meeting"; id: string; line?: number }
  | ({ page: "commands" } & Shows)
  /** `find`: what to point at. */
  | { page: "words"; find?: string }
  /** Doesn't lead away from the page: it opens the other window. `find`: a setting to point at. */
  | { page: "settings"; tab?: Tab; find?: string };

/** What the window with the settings shows. `n` changes when somebody asks for it again. */
export interface Sets {
  tab: Tab;
  find?: string;
  n: number;
}

interface Nav {
  route: Exclude<Route, { page: "settings" }>;
  /** `instead`: the page the user is on isn't there any more; Back doesn't lead to it. */
  go: (to: Route, instead?: boolean) => void;
  /** To the page the user came from. */
  back: () => void;
  sets: Sets | null;
  closeSets: () => void;
}

const Ctx = createContext<Nav | null>(null);

/** The page of the settings that was open last. */
let last: Tab = "general";

/** Pages by the names the tray menu, the command line and older versions use. */
export function routeOf(name: string): Route | null {
  switch (name) {
    case "home":
    case "history":
    case "dictations":
      return { page: "home" };
    case "library":
    case "meetings":
      return { page: "meetings" };
    case "commands":
    case "words":
      return { page: name };
    case "settings":
      return { page: "settings" };
    case "providers":
    case "accounts":
      return { page: "settings", tab: "accounts" };
    // How dictations, meetings and commands are done is on their pages.
    case "models":
    case "ai":
    case "voice":
    case "dictation":
      return { page: "home", how: {} };
    case "microphone":
      return { page: "home", how: { step: "hears" } };
    case "meeting-settings":
      return { page: "meetings", how: {} };
    case "command-settings":
      return { page: "commands", how: {} };
    case "shortcuts":
    case "keys":
      return { page: "settings", tab: "keys" };
    case "general":
    case "about":
      return { page: "settings", tab: name };
    default:
      return name.startsWith("meeting/") ? { page: "meeting", id: name.slice(8) } : null;
  }
}

export function NavProvider({ children }: { children: ReactNode }) {
  const [asked] = useState(() => routeOf(window.location.hash.slice(1)));
  const [route, setRoute] = useState<Nav["route"]>(() => (asked && asked.page !== "settings" ? asked : { page: "home" }));
  const [sets, setSets] = useState<Sets | null>(() => (asked?.page === "settings" ? { tab: asked.tab ?? last, n: 0 } : null));
  // It was opened with a page and how its work is done.
  useEffect(() => {
    if (asked && "how" in asked && asked.how) openHow(asked.page as "home", asked.how);
  }, []);
  const before = useRef<Nav["route"][]>([]);
  const current = useRef(route);
  current.current = route;

  const go = useCallback((to: Route, instead?: boolean) => {
    if (to.page === "settings") {
      last = to.tab ?? last;
      return setSets((s) => ({ tab: last, find: to.find, n: (s?.n ?? 0) + 1 }));
    }
    // The panel belongs to the page, not to the way back.
    const { how, ...page } = to as Extract<Route, Shows>;
    const same = JSON.stringify(page) === JSON.stringify(current.current);
    if (!instead && !same) before.current = [...before.current.slice(-20), current.current];
    if (!same) setRoute(page as Nav["route"]);
    if (!how) return;
    setSets(null);
    // Once its page is there.
    requestAnimationFrame(() => openHow(page.page as "home", how));
  }, []);
  const back = useCallback(() => {
    setRoute(before.current.pop() ?? { page: "home" });
  }, []);
  const closeSets = useCallback(() => setSets(null), []);
  const value = useMemo(() => ({ route, go, back, sets, closeSets }), [route, go, back, sets, closeSets]);
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}

export function useNav(): Nav {
  const n = useContext(Ctx);
  if (!n) throw new Error("useNav outside NavProvider");
  return n;
}
