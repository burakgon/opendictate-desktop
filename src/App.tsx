import { MotionConfig } from "motion/react";
import { useEffect, useRef } from "react";
import { flushSync } from "react-dom";
import { Welcome } from "./components/ChatGpt";
import { askToFind } from "./components/Find";
import { RecordingProvider, useRecording } from "./components/Recorder";
import { Safe } from "./components/Safe";
import { finding, openSearch, Search } from "./components/Search";
import { Side } from "./components/Side";
import { Toast } from "./components/ui";
import { WindowButtons } from "./components/WindowButtons";
import { useEvent } from "./lib/api";
import { useBriefs, useNow } from "./lib/live";
import { NavProvider, routeOf, useNav } from "./lib/nav";
import { isMac } from "./lib/platform";
import { StoreProvider, useStore } from "./lib/store";
import { spread } from "./lib/theme";
import { Dictations } from "./pages/Dictations";
import { MeetingPage } from "./pages/Meeting";
import { Nothing } from "./pages/Nothing";
import { Onboarding } from "./pages/Onboarding";
import { SettingsPage } from "./pages/Settings";
import { lookNow } from "./pages/settings/About";

/** What the menus, the command line and the shortcuts of this window ask for. */
function Commands({ current }: { current: string | null }) {
  const { route, go, back, leave } = useNav();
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
    const rows = ["", ...(briefs ?? []).map((b) => b.id)];
    const to = rows[rows.indexOf(route.page === "dictations" ? "" : (current ?? "")) + by];
    if (to === undefined) return;
    go(to ? { page: "meeting", id: to } : { page: "dictations" }, true);
    requestAnimationFrame(() => document.querySelector<HTMLElement>(".side [aria-current]")?.focus({ preventScroll: true }));
  };
  const act = useRef({ run, step });
  act.current = { run, step };
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      const on = e.target as HTMLElement;
      const mod = isMac ? e.metaKey : e.ctrlKey;
      const typing = on.closest?.("input, textarea, [contenteditable]");
      const busy = document.querySelector("dialog[open], .sheet") || finding.value;
      if (e.key === "Escape" && !typing && !busy && route.page === "settings") return leave();
      if (mod && e.key === "[") return back();
      if (mod && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "k") {
        e.preventDefault();
        return act.current.run("search");
      }
      // Buttons keep their own keys. Only in the list, one means the row above or below.
      if ((e.key === "ArrowUp" || e.key === "ArrowDown") && !mod && !e.altKey && !busy && route.page !== "settings" && on.matches?.(".row, .way")) {
        e.preventDefault();
        return act.current.step(e.key === "ArrowUp" ? -1 : 1);
      }
      // On a Mac the rest is in the menu bar.
      if (isMac || !e.ctrlKey || e.altKey) return;
      const names: Record<string, string> = { r: "record", ".": "record-stop", o: "import", f: "find", "1": "meetings", "2": "dictations", ",": "settings" };
      const name = names[e.key.toLowerCase()];
      if (!name) return;
      e.preventDefault();
      act.current.run(name);
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [route, back, leave]);
  return null;
}

/** What was looked at last. */
const LAST = "page";

function Shell() {
  const { settings, update } = useStore();
  const { route, go } = useNav();
  const briefs = useBriefs();
  useEffect(() => {
    if (route.page === "home") {
      // Whoever only dictates doesn't open the window to see how meetings are recorded.
      if (briefs) go({ page: !briefs.length || localStorage.getItem(LAST) === "dictations" ? "dictations" : "meetings" }, true);
    } else if (route.page !== "settings") localStorage.setItem(LAST, route.page === "dictations" ? "dictations" : "meetings");
  }, [route, !!briefs]);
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
  if (!settings.onboarded)
    return (
      <Safe className="setup">
        {/* The window opens from the button, and where it is day, day breaks. */}
        <Onboarding onDone={(from) => spread(() => flushSync(() => update((s) => void (s.onboarded = true))), from, 900)} />
        <Toast />
      </Safe>
    );

  const known = briefs?.find((b) => b.id === last.current) ?? briefs?.[0];
  const current = route.page === "meeting" ? route.id : (known?.id ?? null);
  newest.current = route.page === "meetings" ? current : null;
  const page = () => {
    if (route.page === "dictations") return <Dictations find={route.find} />;
    if (route.page === "home") return null;
    if (route.page === "settings") return <SettingsPage key={route.tab} tab={route.tab} find={route.find} />;
    if (current) return <MeetingPage key={current} id={current} line={route.page === "meeting" ? route.line : undefined} />;
    return briefs && <Nothing />;
  };
  return (
    <RecordingProvider>
      <Commands current={route.page === "settings" ? null : current} />
      <Welcome />
      <Safe className="side">
        <Side current={current} />
      </Safe>
      <main className="pane">
        <Safe key={route.page === "settings" ? route.tab : route.page === "dictations" ? route.page : current} className="scroll plain">
          {page()}
        </Safe>
        <Toast />
      </main>
      <Search />
    </RecordingProvider>
  );
}

export default function App() {
  return (
    <MotionConfig reducedMotion="user">
      {/* What lies between its parts moves the window. */}
      <div className="win" data-tauri-drag-region>
        <StoreProvider fallback={null}>
          <NavProvider>
            <Shell />
          </NavProvider>
          {!isMac && <WindowButtons />}
        </StoreProvider>
      </div>
    </MotionConfig>
  );
}
