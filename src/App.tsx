import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useRef } from "react";
import { Welcome } from "./components/ChatGpt";
import { Back } from "./components/icons";
import { Recorder, RecordingProvider, useRecording } from "./components/Recorder";
import { FIND } from "./components/Sheet";
import { IconButton, Messages, cx } from "./components/ui";
import { WindowButtons } from "./components/WindowButtons";
import { useEvent } from "./lib/api";
import { useNow } from "./lib/live";
import { NavProvider, routeOf, useNav, type Route } from "./lib/nav";
import { isMac } from "./lib/platform";
import { StoreProvider, useStore } from "./lib/store";
import { Dictations } from "./pages/Dictations";
import { MeetingPage } from "./pages/Meeting";
import { Meetings } from "./pages/Meetings";
import { Onboarding } from "./pages/Onboarding";
import { SettingsPage } from "./pages/Settings";

const PAGES: { name: string; to: Route; is: (r: Route) => boolean }[] = [
  { name: "Meetings", to: { page: "meetings" }, is: (r) => r.page === "meetings" || r.page === "meeting" },
  { name: "Dictations", to: { page: "dictations" }, is: (r) => r.page === "dictations" },
  { name: "Settings", to: { page: "settings", tab: "dictation" }, is: (r) => r.page === "settings" },
];

function Bar() {
  const { route, go, back } = useNav();
  return (
    <header
      data-tauri-drag-region
      className="entry relative z-10 h-[52px] shrink-0 items-center"
      // Double-clicking a drag region already zooms the window on macOS.
      onDoubleClick={isMac ? undefined : (e) => e.target === e.currentTarget && getCurrentWindow().toggleMaximize()}
    >
      <div data-tauri-drag-region className="flex justify-end pr-3">
        {route.page === "meeting" && (
          <IconButton label="Back" onClick={back}>
            <Back />
          </IconButton>
        )}
      </div>
      <div data-tauri-drag-region className={cx("flex items-center pl-[18px]", isMac ? "pr-4" : "pr-2")}>
        <nav className="flex gap-1">
          {PAGES.map((p) => {
            const here = p.is(route);
            return (
              <button
                key={p.name}
                type="button"
                aria-current={here ? "page" : undefined}
                className={cx("rounded-md px-2.5 py-1", here ? "font-medium text-ink" : "text-ink-2 hover:text-ink")}
                onClick={() => go(p.to)}
              >
                {p.name}
              </button>
            );
          })}
        </nav>
        <div data-tauri-drag-region className="h-8 flex-1" />
        <Recorder />
        {!isMac && <WindowButtons />}
      </div>
    </header>
  );
}

function Commands() {
  const { route, go, back } = useNav();
  const { record, stop, open } = useRecording();
  const running = useNow((n) => !!n);

  const run = (name: string) => {
    if (name === "record-call") return void (running || record("computer"));
    if (name === "record-room") return void (running || record("room"));
    if (name === "record-stop") return void (running && stop());
    if (name === "import") return void open();
    if (name === "find") {
      if (route.page === "settings") go({ page: "meetings" });
      window.setTimeout(() => window.dispatchEvent(new Event(FIND)), 30);
      return;
    }
    const to = routeOf(name);
    if (to) go(to);
  };
  useEvent<string>("od://navigate", run);

  const act = useRef(run);
  act.current = run;
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      const typing = (e.target as HTMLElement).closest?.("input, textarea, [contenteditable]");
      if (e.key === "Escape" && !typing && route.page === "meeting" && !document.querySelector("dialog")) return back();
      if ((isMac ? e.metaKey : e.ctrlKey) && e.key === "[") return back();
      // On a Mac the rest is in the menu bar.
      if (isMac || !e.ctrlKey || e.altKey) return;
      const names: Record<string, string> = { r: e.shiftKey ? "record-room" : "record-call", ".": "record-stop", o: "import", f: "find", "1": "meetings", "2": "dictations", ",": "settings" };
      const name = names[e.key.toLowerCase()];
      if (!name) return;
      e.preventDefault();
      act.current(name);
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [route, back]);
  return null;
}

function Shell() {
  const { settings, update } = useStore();
  const { route } = useNav();
  if (!settings.onboarded) return <Onboarding onDone={() => update((s) => void (s.onboarded = true))} />;
  return (
    <RecordingProvider>
      <Commands />
      <Welcome />
      <div className="frame">
        <Bar />
        {route.page === "meetings" && <Meetings />}
        {route.page === "meeting" && <MeetingPage key={route.id} id={route.id} line={route.line} />}
        {route.page === "dictations" && <Dictations />}
        {route.page === "settings" && <SettingsPage tab={route.tab} />}
      </div>
    </RecordingProvider>
  );
}

export default function App() {
  return (
    <Messages>
      <StoreProvider fallback={<div className="frame" />}>
        <NavProvider>
          <Shell />
        </NavProvider>
      </StoreProvider>
    </Messages>
  );
}
