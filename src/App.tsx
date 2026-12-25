import { useEffect, useRef } from "react";
import { Welcome } from "./components/ChatGpt";
import { askToFind } from "./components/Find";
import { RecordingProvider, useRecording } from "./components/Recorder";
import { Safe } from "./components/Safe";
import { Side } from "./components/Side";
import { Messages } from "./components/ui";
import { WindowButtons } from "./components/WindowButtons";
import { useEvent } from "./lib/api";
import { useBriefs, useNow } from "./lib/live";
import { NavProvider, routeOf, useNav } from "./lib/nav";
import { isMac } from "./lib/platform";
import { StoreProvider, useStore } from "./lib/store";
import { Dictations } from "./pages/Dictations";
import { MeetingPage } from "./pages/Meeting";
import { Nothing } from "./pages/Nothing";
import { Onboarding } from "./pages/Onboarding";
import { SettingsPage } from "./pages/Settings";

/** What the menus, the command line and the shortcuts of this window ask for. */
function Commands() {
  const { route, go, back, leave } = useNav();
  const { record, stop, open } = useRecording();
  const running = useNow((n) => !!n);

  const run = (name: string) => {
    if (name === "record-call") return void (running || record("computer"));
    if (name === "record-room") return void (running || record("room"));
    if (name === "record-stop") return void (running && stop());
    if (name === "import") return void open();
    if (name === "find") return void askToFind();
    const to = routeOf(name);
    if (to) go(to);
  };
  useEvent<string>("od://navigate", run);

  const act = useRef(run);
  act.current = run;
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      const typing = (e.target as HTMLElement).closest?.("input, textarea, [contenteditable]");
      if (e.key === "Escape" && !typing && route.page === "settings" && !document.querySelector("dialog, .menu")) return leave();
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
  }, [route, back, leave]);
  return null;
}

function Shell() {
  const { settings, update } = useStore();
  const { route } = useNav();
  const briefs = useBriefs();
  // The meeting that was looked at last is still there after a visit to the settings.
  const last = useRef<string | null>(null);
  if (route.page === "meeting") last.current = route.id;
  // Whoever has begun to do something with the newest one keeps it when there is a newer one.
  const newest = useRef<string | null>(null);
  useEffect(() => {
    const keep = () => void (last.current = newest.current ?? last.current);
    const on = ["pointerdown", "keydown"] as const;
    on.forEach((e) => window.addEventListener(e, keep, true));
    return () => on.forEach((e) => window.removeEventListener(e, keep, true));
  }, []);
  if (!settings.onboarded) return <Onboarding onDone={() => update((s) => void (s.onboarded = true))} />;

  const known = briefs?.find((b) => b.id === last.current) ?? briefs?.[0];
  const current = route.page === "meeting" ? route.id : (known?.id ?? null);
  newest.current = route.page === "meetings" ? current : null;
  const page = () => {
    if (route.page === "dictations") return <Dictations />;
    if (route.page === "settings") return <SettingsPage key={route.tab} tab={route.tab} find={route.find} />;
    if (current) return <MeetingPage key={current} id={current} line={route.page === "meeting" ? route.line : undefined} />;
    return briefs ? <Nothing /> : <div className="main" />;
  };
  return (
    <RecordingProvider>
      <Commands />
      <Welcome />
      <Safe className="side">
        <Side current={current} />
      </Safe>
      <Safe key={route.page === "settings" ? route.tab : route.page === "dictations" ? route.page : current} className="main">
        {page()}
      </Safe>
    </RecordingProvider>
  );
}

export default function App() {
  return (
    // On Windows it is seen above the page, as the title bar.
    <div className="win" data-tauri-drag-region>
      <Messages>
        <StoreProvider fallback={<div className="main" />}>
          <NavProvider>
            <Shell />
          </NavProvider>
          {!isMac && <WindowButtons />}
        </StoreProvider>
      </Messages>
    </div>
  );
}
