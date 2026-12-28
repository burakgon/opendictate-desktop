import { MotionConfig } from "motion/react";
import { useEffect, useRef } from "react";
import { flushSync } from "react-dom";
import { Capsule } from "./components/Capsule";
import { Welcome } from "./components/ChatGpt";
import { askToFind } from "./components/Find";
import { RecordingProvider, useRecording } from "./components/Recorder";
import { Safe } from "./components/Safe";
import { finding, openSearch, Search } from "./components/Search";
import { Side, works } from "./components/Side";
import { Takes } from "./components/Takes";
import { Toast } from "./components/ui";
import { WindowButtons } from "./components/WindowButtons";
import { useEvent } from "./lib/api";
import { useBriefs, useNow } from "./lib/live";
import { NavProvider, routeOf, useNav, type Route } from "./lib/nav";
import { isMac } from "./lib/platform";
import { Light } from "./light/Light";
import { StoreProvider, useStore } from "./lib/store";
import { spread } from "./lib/theme";
import { CommandsPage } from "./pages/Commands";
import { Home } from "./pages/Home";
import { MeetingsPage } from "./pages/Meetings";
import { MeetingPage } from "./pages/Meeting";
import { Onboarding } from "./pages/Onboarding";
import { SettingsWindow } from "./pages/Settings";
import { lookNow } from "./pages/settings/About";
import { How } from "./pages/how/How";
import { WordsPage } from "./pages/Words";

/** What the menus, the command line and the shortcuts of this window ask for. */
function Commands({ current }: { current: string | null }) {
  const { route, go, back, sets, closeSets } = useNav();
  const { record, stop, open } = useRecording();
  const running = useNow((n) => !!n);
  const briefs = useBriefs();

  const run = (name: string) => {
    if (name === "record") return void (running || record());
    if (name === "record-stop") return void (running && stop());
    if (name === "import") return void open();
    if (name === "search") return finding.value ? finding.set(false) : openSearch();
    // Where there is nothing to search on the page itself, everything is searched.
    if (name === "find") return void (askToFind() && openSearch());
    if (name === "update") lookNow();
    const to = routeOf(name === "update" ? "about" : name);
    if (!to) return;
    finding.set(false);
    go(to);
  };
  useEvent<string>("od://navigate", run);

  /** From one row of the list to the next. */
  const step = (by: number) => {
    const rows: Route[] = [{ page: "home" }, { page: "meetings" }, { page: "commands" }, { page: "words" }, ...(briefs ?? []).filter(works).map((b): Route => ({ page: "meeting", id: b.id }))];
    const at = rows.findIndex((r) => (r.page === "meeting" ? r.id === current : r.page === route.page));
    // A meeting that isn't among them belongs to the meetings.
    const to = rows[(at < 0 ? 1 : at) + by];
    if (!to) return;
    go(to, true);
    requestAnimationFrame(() => document.querySelector<HTMLElement>(".side [aria-current]")?.focus({ preventScroll: true }));
  };
  const act = useRef({ run, step });
  act.current = { run, step };
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      const on = e.target as HTMLElement;
      const mod = isMac ? e.metaKey : e.ctrlKey;
      const typing = on.closest?.("input, textarea, [contenteditable]");
      const busy = document.querySelector("dialog[open], .sheet, .how") || finding.value;
      if (e.key === "Escape" && !typing && !busy && sets) return closeSets();
      if (mod && e.key === "[") return back();
      if (mod && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "k") {
        e.preventDefault();
        return act.current.run("search");
      }
      // Buttons keep their own keys. Only in the list, one means the row above or below.
      if ((e.key === "ArrowUp" || e.key === "ArrowDown") && !mod && !e.altKey && !busy && on.matches?.(".row, .way")) {
        e.preventDefault();
        return act.current.step(e.key === "ArrowUp" ? -1 : 1);
      }
      if (mod && e.key === ",") {
        e.preventDefault();
        return act.current.run("settings");
      }
      // On a Mac the rest is in the menu bar.
      if (isMac || !e.ctrlKey || e.altKey) return;
      const names: Record<string, string> = { r: "record", ".": "record-stop", o: "import", f: "find", "1": "home", "2": "meetings", "3": "commands", "4": "words" };
      const name = names[e.key.toLowerCase()];
      if (!name) return;
      e.preventDefault();
      act.current.run(name);
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [route, back, sets, closeSets]);
  return null;
}

function Shell() {
  const { settings, update } = useStore();
  const { route } = useNav();
  if (!settings.onboarded)
    return (
      <Safe className="setup">
        {/* The window opens from the button, and where it is day, day breaks. */}
        <Onboarding onDone={(from) => spread(() => flushSync(() => update((s) => void (s.onboarded = true))), from, 900)} />
        <Toast />
      </Safe>
    );

  const current = route.page === "meeting" ? route.id : null;
  const page = () => {
    switch (route.page) {
      case "home":
        return <Home />;
      case "commands":
        return <CommandsPage />;
      case "words":
        return <WordsPage find={route.find} />;
      case "meetings":
        return <MeetingsPage />;
      case "meeting":
        return <MeetingPage key={route.id} id={route.id} line={route.line} />;
    }
  };
  return (
    <RecordingProvider>
      <Commands current={current} />
      <Welcome />
      <Safe className="side">
        <Side current={current} />
      </Safe>
      <main className="pane">
        <Light />
        <Safe key={current ?? route.page} className="scroll plain">
          {page()}
        </Safe>
        <Capsule />
        <Takes />
        <Toast />
      </main>
      <How />
      <Search />
    </RecordingProvider>
  );
}

export default function App() {
  return (
    <MotionConfig reducedMotion="user">
      <StoreProvider fallback={null}>
        <NavProvider>
          <div className="desk">
            {/* What lies between its parts moves the window. */}
            <div className="win" data-tauri-drag-region>
              <Shell />
              {!isMac && <WindowButtons />}
            </div>
            <SettingsWindow />
          </div>
        </NavProvider>
      </StoreProvider>
    </MotionConfig>
  );
}
